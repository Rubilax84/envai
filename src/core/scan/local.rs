//! A model served on this computer, asked as an OpenAI-compatible server is
//! (Ollama, LM Studio, llama.cpp): it is given no tools at all, and the
//! files never leave the computer. Its address is checked again here, and
//! neither a redirect nor a proxy can take the question elsewhere.

use std::time::Duration;

use anyhow::{Context, Result, bail};
use serde_json::{Value, json};
use ureq::Agent;

use super::judge::{Model, Question, Reply};
use super::settings::local;

/// The most of an answer that is read.
const ANSWER: u64 = 1024 * 1024;

pub struct Local {
    pub url: String,
    pub model: String,
}

impl Local {
    /// What is sent: the question, and the answer's shape to keep to.
    pub fn body(&self, question: &Question) -> Value {
        json!({
            "model": self.model,
            "temperature": 0,
            "messages": [
                {"role": "system", "content": question.system},
                {"role": "user", "content": question.user},
            ],
            "response_format": {"type": "json_schema", "json_schema": {
                "name": "verdicts", "strict": true, "schema": question.schema,
            }},
        })
    }
}

impl Model for Local {
    fn id(&self) -> String {
        format!("local:{}", self.model)
    }

    fn payer(&self) -> String {
        "local".to_owned()
    }

    fn version(&self) -> String {
        self.url.clone()
    }

    fn ask(&self, question: &Question, limit: Duration) -> Result<Reply> {
        let url = local(&self.url)?;
        let agent: Agent = Agent::config_builder()
            .timeout_global(Some(limit))
            .max_redirects(0)
            .proxy(None)
            .http_status_as_error(false)
            .user_agent("envai")
            .build()
            .into();
        let address = format!("{url}/chat/completions");
        let mut response = agent
            .post(&address)
            .header("content-type", "application/json")
            .send(self.body(question).to_string())
            .with_context(|| format!("cannot reach {address}"))?;
        let status = response.status();
        let text = response
            .body_mut()
            .with_config()
            .limit(ANSWER)
            .read_to_string()?;
        if !status.is_success() {
            bail!("{address} answered {status}")
        }
        answer(&text)
    }
}

/// The model's message in the server's answer; any tool call it asks for
/// counts as one used.
pub fn answer(text: &str) -> Result<Reply> {
    let said: Value = serde_json::from_str(text).context("the local judge's answer is not JSON")?;
    let message = said
        .pointer("/choices/0/message")
        .context("the local judge said nothing")?;
    let calls = message.get("tool_calls").and_then(Value::as_array);
    Ok(Reply {
        answer: message
            .get("content")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_owned(),
        raw: text.to_owned(),
        used_tools: calls.is_some_and(|calls| !calls.is_empty()),
    })
}

#[cfg(test)]
mod tests {
    use std::io::{Read, Write};
    use std::net::TcpListener;

    use super::*;
    use crate::core::scan::judge::schema;

    fn asked() -> Question {
        Question {
            system: "S".into(),
            user: "U".into(),
            schema: schema(),
            planted: None,
        }
    }

    /// A server on this computer that answers once with `status` and `body`,
    /// and gives back what it was asked.
    fn serve(status: &str, body: &str) -> (String, std::thread::JoinHandle<String>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!(
            "http://127.0.0.1:{}/v1",
            listener.local_addr().unwrap().port()
        );
        let reply = format!(
            "HTTP/1.1 {status}\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
            body.len()
        );
        let served = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut asked = Vec::new();
            let mut buffer = [0; 65536];
            loop {
                let read = stream.read(&mut buffer).unwrap();
                asked.extend_from_slice(&buffer[..read]);
                let text = String::from_utf8_lossy(&asked);
                if let Some(head) = text.find("\r\n\r\n") {
                    let length = text[..head]
                        .lines()
                        .find_map(|line| {
                            line.to_lowercase()
                                .strip_prefix("content-length: ")
                                .map(|it| it.trim().parse::<usize>().unwrap())
                        })
                        .unwrap_or(0);
                    if asked.len() >= head + 4 + length {
                        break;
                    }
                }
            }
            stream.write_all(reply.as_bytes()).unwrap();
            String::from_utf8_lossy(&asked).into_owned()
        });
        (url, served)
    }

    #[test]
    fn the_local_model_is_asked_the_question_with_its_shape_and_no_tools() {
        let body = r#"{"choices": [{"message": {"content": "{\"files\": []}"}}]}"#;
        let (url, served) = serve("200 OK", body);
        let local = Local {
            url,
            model: "small".into(),
        };
        let reply = local.ask(&asked(), Duration::from_secs(5)).unwrap();
        assert_eq!(
            (reply.answer.as_str(), reply.used_tools),
            ("{\"files\": []}", false)
        );
        let asked = served.join().unwrap();
        assert!(asked.starts_with("POST /v1/chat/completions"), "{asked}");
        assert!(asked.contains("\"json_schema\"") && !asked.contains("\"tools\""));
        assert_eq!(local.id(), "local:small");
    }

    #[test]
    fn a_local_model_that_fails_or_asks_for_a_tool_says_so() {
        let (url, served) = serve("500 Internal Server Error", "{}");
        let local = Local {
            url,
            model: "m".into(),
        };
        let error = local.ask(&asked(), Duration::from_secs(5)).unwrap_err();
        assert!(error.to_string().contains("500"), "{error}");
        served.join().unwrap();
        let called = r#"{"choices": [{"message": {"content": "", "tool_calls": [{"id": "1"}]}}]}"#;
        assert!(answer(called).unwrap().used_tools);
        assert!(answer("{}").is_err() && answer("nope").is_err());
        let away = Local {
            url: "http://example.com/v1".into(),
            model: "m".into(),
        };
        let error = away
            .ask(&asked(), Duration::from_secs(1))
            .unwrap_err()
            .to_string();
        assert!(
            error.contains("this computer alone"),
            "checked again as it is used: {error}"
        );
    }

    #[test]
    fn a_redirect_is_not_followed() {
        let (url, served) = serve("302 Found\r\nlocation: http://example.com/", "");
        let local = Local {
            url,
            model: "m".into(),
        };
        let error = local.ask(&asked(), Duration::from_secs(5)).unwrap_err();
        assert!(error.to_string().contains("302"), "{error}");
        served.join().unwrap();
    }
}
