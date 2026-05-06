use serde::{Deserialize, Serialize};
use std::io::{BufRead, BufReader, Write};

/// AI provider configuration
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AIConfig {
    pub enabled: bool,
    pub endpoint: String,
    pub model: String,
    pub api_key: String,
}

impl Default for AIConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            endpoint: "https://api.openai.com/v1".to_string(),
            model: "gpt-4o-mini".to_string(),
            api_key: String::new(),
        }
    }
}

/// Chat message for OpenAI API
#[derive(Debug, Serialize, Deserialize)]
struct ChatMessage {
    role: String,
    content: String,
}

#[derive(Debug, Serialize, Deserialize)]
struct ChatRequest {
    model: String,
    messages: Vec<ChatMessage>,
    max_tokens: u32,
    temperature: f32,
    #[serde(skip_serializing_if = "Option::is_none")]
    stream: Option<bool>,
}

#[derive(Debug, Deserialize)]
struct ChatResponse {
    choices: Vec<ChatChoice>,
}

#[derive(Debug, Deserialize)]
struct ChatChoice {
    message: ChatMessage,
}

#[derive(Debug, Deserialize)]
struct StreamChunk {
    choices: Vec<StreamDelta>,
}

#[derive(Debug, Deserialize)]
struct StreamDelta {
    delta: DeltaContent,
}

#[derive(Debug, Deserialize)]
struct DeltaContent {
    content: Option<String>,
}

impl AIConfig {
    /// Test connection by sending a simple chat request
    pub fn test_connection(&self) -> Result<String, String> {
        if self.api_key.is_empty() {
            return Err("API key is empty".to_string());
        }
        if self.endpoint.is_empty() {
            return Err("Endpoint is empty".to_string());
        }

        let client = reqwest::blocking::Client::builder()
            .timeout(std::time::Duration::from_secs(10))
            .build()
            .map_err(|e| e.to_string())?;

        let request = ChatRequest {
            model: self.model.clone(),
            messages: vec![ChatMessage {
                role: "user".to_string(),
                content: "hi".to_string(),
            }],
            max_tokens: 5,
            temperature: 0.0,
            stream: None,
        };

        let url = format!("{}/chat/completions", self.endpoint.trim_end_matches('/'));
        let resp = client
            .post(&url)
            .header("Authorization", format!("Bearer {}", self.api_key))
            .header("Content-Type", "application/json")
            .json(&request)
            .send()
            .map_err(|e| format!("Request failed: {}", e))?;

        if resp.status().is_success() {
            Ok("connected".to_string())
        } else {
            let status = resp.status();
            let body = resp.text().unwrap_or_default();
            Err(format!("HTTP {}: {}", status, body))
        }
    }

    /// Send a chat request and get the response text
    pub fn chat(&self, system_prompt: &str, user_prompt: &str) -> Result<String, String> {
        let client = reqwest::blocking::Client::builder()
            .timeout(std::time::Duration::from_secs(30))
            .build()
            .map_err(|e| e.to_string())?;

        let request = ChatRequest {
            model: self.model.clone(),
            messages: vec![
                ChatMessage {
                    role: "system".to_string(),
                    content: system_prompt.to_string(),
                },
                ChatMessage {
                    role: "user".to_string(),
                    content: user_prompt.to_string(),
                },
            ],
            max_tokens: 1024,
            temperature: 0.3,
            stream: None,
        };

        let url = format!("{}/chat/completions", self.endpoint.trim_end_matches('/'));
        let resp = client
            .post(&url)
            .header("Authorization", format!("Bearer {}", self.api_key))
            .header("Content-Type", "application/json")
            .json(&request)
            .send()
            .map_err(|e| format!("Request failed: {}", e))?;

        if !resp.status().is_success() {
            let status = resp.status();
            let body = resp.text().unwrap_or_default();
            return Err(format!("HTTP {}: {}", status, body));
        }

        let chat_resp: ChatResponse =
            serde_json::from_str(&resp.text().map_err(|e| e.to_string())?)
                .map_err(|e| format!("Failed to parse response: {}", e))?;

        Ok(chat_resp
            .choices
            .first()
            .map(|c| c.message.content.clone())
            .unwrap_or_default())
    }

    /// Send a streaming chat request and print chunks to stdout (for debugging)
    /// Returns the full concatenated response text
    pub fn chat_stream(&self, system_prompt: &str, user_prompt: &str) -> Result<String, String> {
        let client = reqwest::blocking::Client::builder()
            .timeout(std::time::Duration::from_secs(60))
            .build()
            .map_err(|e| e.to_string())?;

        let request = ChatRequest {
            model: self.model.clone(),
            messages: vec![
                ChatMessage {
                    role: "system".to_string(),
                    content: system_prompt.to_string(),
                },
                ChatMessage {
                    role: "user".to_string(),
                    content: user_prompt.to_string(),
                },
            ],
            max_tokens: 1024,
            temperature: 0.3,
            stream: Some(true),
        };

        let url = format!("{}/chat/completions", self.endpoint.trim_end_matches('/'));
        let mut resp = client
            .post(&url)
            .header("Authorization", format!("Bearer {}", self.api_key))
            .header("Content-Type", "application/json")
            .json(&request)
            .send()
            .map_err(|e| format!("Request failed: {}", e))?;

        if !resp.status().is_success() {
            let status = resp.status();
            let body = resp.text().unwrap_or_default();
            return Err(format!("HTTP {}: {}", status, body));
        }

        let reader = BufReader::new(resp);
        let mut full_text = String::new();

        println!("[AI Stream] ===== START =====");

        for line in reader.lines() {
            let line = line.map_err(|e| format!("Read error: {}", e))?;
            // SSE format: "data: {...}"
            if !line.starts_with("data: ") {
                continue;
            }
            let data = &line[6..];
            if data == "[DONE]" {
                break;
            }
            // Parse stream chunk
            if let Ok(chunk) = serde_json::from_str::<StreamChunk>(data) {
                for choice in chunk.choices {
                    if let Some(content) = choice.delta.content {
                        print!("{}", content);
                        std::io::stdout().flush().ok();
                        full_text.push_str(&content);
                    }
                }
            }
        }

        println!("\n[AI Stream] ===== END =====");

        Ok(full_text)
    }

    /// Semantic search: given a query and clips, return relevant clip indices
    pub fn semantic_search(
        &self,
        query: &str,
        clips: &[(usize, String, String)], // (index, clip_type, content_preview)
    ) -> Result<Vec<usize>, String> {
        let context: String = clips
            .iter()
            .map(|(i, t, c)| format!("{}. [{}] {}", i, t, c))
            .collect::<Vec<_>>()
            .join("\n");

        let system_prompt = "You are a semantic search assistant. Given a user query and clipboard entries, return the indices of the most relevant entries. Return ONLY a JSON array of numbers, like [1,3,5]. If no entries are relevant, return []. Example: [1,2,4]";

        let user_prompt = format!(
            "User query: \"{}\"\n\nClipboard entries:\n{}\n\n\
            Return the indices of entries most relevant to the query (max 5):",
            query, context
        );

        let result = self.chat_stream(system_prompt, &user_prompt)?;

        // Parse result like "[1,3,5]" or " [1, 3, 5] "
        let cleaned = result
            .trim()
            .trim_start_matches('[')
            .trim_end_matches(']')
            .trim();

        if cleaned.is_empty() {
            return Ok(vec![]);
        }

        let indices: Vec<usize> = cleaned
            .split(',')
            .filter_map(|s| s.trim().parse::<usize>().ok())
            .collect();

        Ok(indices)
    }
}
