use crate::AuthError;
use std::{
    net::{IpAddr, SocketAddr},
    time::Duration,
};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream},
};
use tokio_util::sync::CancellationToken;
use url::Url;

const MAX_REQUEST: usize = 8192;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Callback {
    pub code: String,
}

pub struct CallbackListener {
    listener: TcpListener,
    path: String,
    expected_state: String,
}

impl CallbackListener {
    pub async fn bind(redirect: &Url, expected_state: &str) -> Result<Self, AuthError> {
        let host = redirect
            .host_str()
            .ok_or_else(|| AuthError::Callback("redirect host missing".into()))?;
        let ip: IpAddr = match host {
            "localhost" | "127.0.0.1" => "127.0.0.1".parse().expect("literal"),
            "::1" => "::1".parse().expect("literal"),
            _ => return Err(AuthError::Callback("callback must bind to loopback".into())),
        };
        let port = redirect
            .port()
            .ok_or_else(|| AuthError::Callback("redirect port missing".into()))?;
        let listener = TcpListener::bind(SocketAddr::new(ip, port))
            .await
            .map_err(|e| AuthError::Callback(format!("cannot bind {host}:{port}: {e}")))?;
        Ok(Self {
            listener,
            path: redirect.path().to_owned(),
            expected_state: expected_state.to_owned(),
        })
    }

    pub async fn wait(
        self,
        timeout: Duration,
        cancel: CancellationToken,
    ) -> Result<Callback, AuthError> {
        tokio::select! {
            () = cancel.cancelled() => Err(AuthError::Cancelled),
            result = tokio::time::timeout(timeout, self.accept()) => result.map_err(|_| AuthError::Timeout)?,
        }
    }

    async fn accept(self) -> Result<Callback, AuthError> {
        let (mut stream, peer) = self
            .listener
            .accept()
            .await
            .map_err(|e| AuthError::Callback(e.to_string()))?;
        if !peer.ip().is_loopback() {
            return Err(AuthError::Callback("non-loopback peer rejected".into()));
        }
        let result = read_callback(&mut stream, &self.path, &self.expected_state).await;
        let (status, body) = if result.is_ok() {
            (
                "200 OK",
                "Authorization complete. You may return to EVENTUALLY.",
            )
        } else {
            (
                "400 Bad Request",
                "Authorization failed. Return to EVENTUALLY for details.",
            )
        };
        let response = format!(
            "HTTP/1.1 {status}\r\nContent-Type: text/plain; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        );
        let _ = stream.write_all(response.as_bytes()).await;
        result
    }
}

async fn read_callback(
    stream: &mut TcpStream,
    path: &str,
    expected_state: &str,
) -> Result<Callback, AuthError> {
    let mut buffer = vec![0_u8; MAX_REQUEST + 1];
    let size = tokio::time::timeout(Duration::from_secs(5), stream.read(&mut buffer))
        .await
        .map_err(|_| AuthError::Timeout)?
        .map_err(|e| AuthError::Callback(e.to_string()))?;
    if size == 0 || size > MAX_REQUEST {
        return Err(AuthError::Callback("invalid callback request size".into()));
    }
    let request = std::str::from_utf8(&buffer[..size])
        .map_err(|_| AuthError::Callback("callback request is not UTF-8".into()))?;
    parse_callback_request(request, path, expected_state)
}

fn parse_callback_request(
    request: &str,
    path: &str,
    expected_state: &str,
) -> Result<Callback, AuthError> {
    let line = request
        .lines()
        .next()
        .ok_or_else(|| AuthError::Callback("missing request line".into()))?;
    let mut parts = line.split_whitespace();
    if parts.next() != Some("GET") {
        return Err(AuthError::Callback("callback must use GET".into()));
    }
    let target = parts
        .next()
        .ok_or_else(|| AuthError::Callback("missing callback target".into()))?;
    let url = Url::parse(&format!("http://localhost{target}"))
        .map_err(|_| AuthError::Callback("malformed callback target".into()))?;
    if url.path() != path {
        return Err(AuthError::Callback("unexpected callback path".into()));
    }
    let values: std::collections::HashMap<_, _> = url.query_pairs().into_owned().collect();
    if let Some(error) = values.get("error") {
        return Err(AuthError::Denied(
            values.get("error_description").unwrap_or(error).clone(),
        ));
    }
    if values.get("state").map(String::as_str) != Some(expected_state) {
        return Err(AuthError::InvalidState);
    }
    let code = values
        .get("code")
        .filter(|x| !x.is_empty())
        .cloned()
        .ok_or_else(|| AuthError::Callback("authorization code missing".into()))?;
    Ok(Callback { code })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn accepts_expected_callback() {
        assert_eq!(
            parse_callback_request(
                "GET /callback?code=secret&state=state HTTP/1.1\r\n\r\n",
                "/callback",
                "state"
            )
            .unwrap(),
            Callback {
                code: "secret".into()
            }
        );
    }
    #[test]
    fn rejects_invalid_state_without_echoing_it() {
        assert!(matches!(
            parse_callback_request(
                "GET /callback?code=secret&state=wrong HTTP/1.1\r\n\r\n",
                "/callback",
                "state"
            ),
            Err(AuthError::InvalidState)
        ));
    }
    #[test]
    fn handles_denial() {
        assert!(matches!(
            parse_callback_request(
                "GET /callback?error=access_denied&error_description=no HTTP/1.1\r\n\r\n",
                "/callback",
                "state"
            ),
            Err(AuthError::Denied(_))
        ));
    }
    #[test]
    fn rejects_wrong_path_and_method() {
        assert!(
            parse_callback_request("POST /callback HTTP/1.1\r\n\r\n", "/callback", "state")
                .is_err()
        );
        assert!(
            parse_callback_request(
                "GET /other?state=state&code=x HTTP/1.1\r\n\r\n",
                "/callback",
                "state"
            )
            .is_err()
        );
    }
    #[tokio::test]
    async fn cancellation_stops_listener() {
        let url = Url::parse("http://127.0.0.1:0/callback").unwrap();
        let listener = CallbackListener::bind(&url, "state").await.unwrap();
        let cancel = CancellationToken::new();
        cancel.cancel();
        assert!(matches!(
            listener.wait(Duration::from_secs(1), cancel).await,
            Err(AuthError::Cancelled)
        ));
    }
}
