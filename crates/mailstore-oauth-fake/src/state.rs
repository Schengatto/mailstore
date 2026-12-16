use std::collections::{HashMap, HashSet};
use std::sync::{Mutex, MutexGuard, PoisonError};

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use sha2::{Digest, Sha256};

use crate::script::TokenScript;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TokenRequest {
    pub fields: Vec<(String, String)>,
}

impl TokenRequest {
    pub fn field(&self, name: &str) -> Option<&str> {
        self.fields
            .iter()
            .find(|(field_name, _)| field_name == name)
            .map(|(_, value)| value.as_str())
    }
}

pub(crate) struct IssuedTokens {
    pub access_token: String,
    pub refresh_token: Option<String>,
}

#[derive(Default)]
struct Inner {
    codes: HashMap<String, String>,
    refresh_tokens: HashSet<String>,
    counter: u64,
    requests: Vec<TokenRequest>,
}

impl Inner {
    fn next_token(&mut self, prefix: &str, kind: &str) -> String {
        self.counter += 1;
        format!("{prefix}-{kind}-{}", self.counter)
    }

    fn next_refresh_token(&mut self, prefix: &str) -> String {
        let token = self.next_token(prefix, "refresh");
        self.refresh_tokens.insert(token.clone());
        token
    }
}

pub(crate) struct ServerState {
    script: TokenScript,
    inner: Mutex<Inner>,
}

impl ServerState {
    pub(crate) fn new(script: TokenScript) -> Self {
        Self {
            script,
            inner: Mutex::new(Inner::default()),
        }
    }

    pub(crate) fn script(&self) -> &TokenScript {
        &self.script
    }

    pub(crate) fn record(&self, request: TokenRequest) {
        self.lock().requests.push(request);
    }

    pub(crate) fn requests(&self) -> Vec<TokenRequest> {
        self.lock().requests.clone()
    }

    pub(crate) fn issue_code(&self, challenge: &str) -> String {
        let mut inner = self.lock();
        let code = inner.next_token(&self.script.token_prefix, "code");
        inner.codes.insert(code.clone(), challenge.to_owned());
        code
    }

    pub(crate) fn issue_refresh_token(&self) -> String {
        self.lock().next_refresh_token(&self.script.token_prefix)
    }

    pub(crate) fn exchange_code(&self, code: &str, verifier: &str) -> Option<IssuedTokens> {
        let mut inner = self.lock();
        let challenge = inner.codes.remove(code)?;
        if challenge != challenge_for(verifier) {
            return None;
        }
        let prefix = &self.script.token_prefix;
        let access_token = inner.next_token(prefix, "access");
        let refresh_token = self
            .script
            .grant_refresh_token
            .then(|| inner.next_refresh_token(prefix));
        Some(IssuedTokens {
            access_token,
            refresh_token,
        })
    }

    pub(crate) fn refresh(&self, refresh_token: &str) -> Option<IssuedTokens> {
        let mut inner = self.lock();
        if !inner.refresh_tokens.contains(refresh_token) {
            return None;
        }
        let prefix = &self.script.token_prefix;
        let access_token = inner.next_token(prefix, "access");
        if !self.script.rotate_refresh_token {
            return Some(IssuedTokens {
                access_token,
                refresh_token: None,
            });
        }
        inner.refresh_tokens.remove(refresh_token);
        Some(IssuedTokens {
            access_token,
            refresh_token: Some(inner.next_refresh_token(prefix)),
        })
    }

    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

fn challenge_for(verifier: &str) -> String {
    URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()))
}
