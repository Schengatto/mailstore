#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TokenFault {
    InvalidGrant,
    InvalidGrantOnRefresh,
    ErrorCode(&'static str),
    Status(u16),
    OversizedBody,
    MalformedJson,
    TokenType(&'static str),
    Stall,
}

#[derive(Clone, Debug)]
pub struct TokenScript {
    pub token_prefix: String,
    pub expires_in: u64,
    pub rotate_refresh_token: bool,
    pub grant_refresh_token: bool,
    pub fault: Option<TokenFault>,
}

impl Default for TokenScript {
    fn default() -> Self {
        Self {
            token_prefix: "fake".to_owned(),
            expires_in: 3600,
            rotate_refresh_token: false,
            grant_refresh_token: true,
            fault: None,
        }
    }
}

impl TokenScript {
    pub fn with_token_prefix(mut self, token_prefix: &str) -> Self {
        self.token_prefix = token_prefix.to_owned();
        self
    }

    pub fn with_expires_in(mut self, expires_in: u64) -> Self {
        self.expires_in = expires_in;
        self
    }

    pub fn with_rotating_refresh_token(mut self) -> Self {
        self.rotate_refresh_token = true;
        self
    }

    pub fn without_refresh_token(mut self) -> Self {
        self.grant_refresh_token = false;
        self
    }

    pub fn with_fault(mut self, fault: TokenFault) -> Self {
        self.fault = Some(fault);
        self
    }
}
