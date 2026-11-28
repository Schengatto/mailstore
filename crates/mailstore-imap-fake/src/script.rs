use crate::request::Request;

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
    StallExamineOf(&'static str),
    StallFetchOf(u32),
    RejectExamineOf(&'static str),
    RejectFetchOf(u32),
    EmptyBodyFor(u32),
    RejectList,
    RejectSearchOf(&'static str),
    CloseDuringExamineOf(&'static str),
    CloseDuringSearchOf(&'static str),
    FloodSearchOf(&'static str),
    EndlessSearchOf(&'static str),
    EndlessList,
    EndlessFetchOf(u32),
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
    pub uid_next_floor: u32,
}

impl FakeFolder {
    pub fn new(name: &str, uid_validity: u32) -> Self {
        Self {
            name: name.to_owned(),
            selectable: true,
            uid_validity,
            messages: Vec::new(),
            uid_next_floor: 1,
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

    pub fn with_uid_next(mut self, uid_next: u32) -> Self {
        self.uid_next_floor = uid_next;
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
            .max(self.uid_next_floor)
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

    pub(crate) fn stalls(&self, request: &Request) -> bool {
        let first_argument = request.arguments.first().map(String::as_str);
        self.faults.iter().any(|fault| match fault {
            Fault::StallOn(verb) => *verb == request.verb,
            Fault::StallExamineOf(folder) => {
                request.verb == "EXAMINE" && first_argument == Some(*folder)
            }
            Fault::StallFetchOf(uid) => {
                request.verb == "UID FETCH" && first_argument == Some(uid.to_string().as_str())
            }
            _ => false,
        })
    }

    pub(crate) fn rejects_examine_of(&self, folder: &str) -> bool {
        self.faults
            .iter()
            .any(|fault| matches!(fault, Fault::RejectExamineOf(rejected) if *rejected == folder))
    }

    pub(crate) fn rejects_search_of(&self, folder: &str) -> bool {
        self.faults
            .iter()
            .any(|fault| matches!(fault, Fault::RejectSearchOf(rejected) if *rejected == folder))
    }

    pub(crate) fn floods_search_of(&self, folder: &str) -> bool {
        self.faults
            .iter()
            .any(|fault| matches!(fault, Fault::FloodSearchOf(flooded) if *flooded == folder))
    }

    pub(crate) fn closes_during(&self, request: &Request, selected: Option<&str>) -> bool {
        let first_argument = request.arguments.first().map(String::as_str);
        self.faults.iter().any(|fault| match fault {
            Fault::CloseDuringExamineOf(folder) => {
                request.verb == "EXAMINE" && first_argument == Some(*folder)
            }
            Fault::CloseDuringSearchOf(folder) => {
                request.verb == "UID SEARCH" && selected == Some(*folder)
            }
            _ => false,
        })
    }

    pub(crate) fn rejects_fetch_of(&self, uid: u32) -> bool {
        self.has_fault(Fault::RejectFetchOf(uid))
    }

    pub(crate) fn empties_body_of(&self, uid: u32) -> bool {
        self.has_fault(Fault::EmptyBodyFor(uid))
    }
}
