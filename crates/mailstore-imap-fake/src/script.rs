#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ListenMode {
    ImplicitTls,
    StartTls,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fault {
    RefuseStartTls,
    SilentGreeting,
    StallOn(&'static str),
    OmitUidNext,
}

#[derive(Clone, Debug)]
pub struct FakeMessage {
    pub uid: u32,
    pub flags: Vec<String>,
    pub raw: Vec<u8>,
}

#[derive(Clone, Debug)]
pub struct FakeFolder {
    pub name: String,
    pub selectable: bool,
    pub uid_validity: u32,
    pub messages: Vec<FakeMessage>,
}

impl FakeFolder {
    pub fn new(name: &str, uid_validity: u32) -> Self {
        Self {
            name: name.to_owned(),
            selectable: true,
            uid_validity,
            messages: Vec::new(),
        }
    }

    pub fn with_message(mut self, uid: u32, raw: &[u8]) -> Self {
        self.messages.push(FakeMessage {
            uid,
            flags: Vec::new(),
            raw: raw.to_vec(),
        });
        self
    }

    pub fn with_flags(mut self, uid: u32, flags: &[&str]) -> Self {
        if let Some(message) = self.messages.iter_mut().find(|message| message.uid == uid) {
            message.flags = flags.iter().map(|flag| (*flag).to_owned()).collect();
        }
        self
    }

    pub fn not_selectable(mut self) -> Self {
        self.selectable = false;
        self
    }

    pub(crate) fn uid_next(&self) -> u32 {
        self.messages
            .iter()
            .map(|message| message.uid)
            .max()
            .map_or(1, |highest| highest + 1)
    }
}

#[derive(Clone, Debug)]
pub struct FakeAccount {
    pub username: String,
    pub password: String,
    pub access_token: Option<String>,
    pub folders: Vec<FakeFolder>,
}

impl FakeAccount {
    pub fn new(username: &str, password: &str) -> Self {
        Self {
            username: username.to_owned(),
            password: password.to_owned(),
            access_token: None,
            folders: Vec::new(),
        }
    }

    pub fn with_access_token(mut self, token: &str) -> Self {
        self.access_token = Some(token.to_owned());
        self
    }

    pub fn with_folder(mut self, folder: FakeFolder) -> Self {
        self.folders.push(folder);
        self
    }

    pub(crate) fn folder(&self, name: &str) -> Option<&FakeFolder> {
        self.folders.iter().find(|folder| folder.name == name)
    }
}

#[derive(Clone, Debug)]
pub struct FakeScript {
    pub mode: ListenMode,
    pub account: FakeAccount,
    pub faults: Vec<Fault>,
}

impl FakeScript {
    pub fn new(mode: ListenMode, account: FakeAccount) -> Self {
        Self {
            mode,
            account,
            faults: Vec::new(),
        }
    }

    pub fn with_fault(mut self, fault: Fault) -> Self {
        self.faults.push(fault);
        self
    }

    pub(crate) fn has_fault(&self, fault: Fault) -> bool {
        self.faults.contains(&fault)
    }

    pub(crate) fn stalls_on(&self, verb: &str) -> bool {
        self.faults
            .iter()
            .any(|fault| matches!(fault, Fault::StallOn(stalled) if *stalled == verb))
    }
}
