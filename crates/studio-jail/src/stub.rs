//! Elsewhere than Windows: the same API, every call [`io::ErrorKind::Unsupported`].

use std::fs::File;
use std::io;
use std::path::Path;
use std::time::Duration;

use crate::{Exit, Limits};

fn unsupported<T>() -> io::Result<T> {
    Err(io::Error::new(
        io::ErrorKind::Unsupported,
        "jailed processes need Windows",
    ))
}

pub fn spawn(
    _exe: &Path,
    _args: &[&str],
    _limits: &Limits,
    _profile: &profile::Profile,
) -> io::Result<Child> {
    unsupported()
}

/// Never made: [`spawn`] always fails here.
pub struct Child {
    pub stdin: Option<File>,
    pub stdout: Option<File>,
}

impl Child {
    pub fn peak_memory(&self) -> io::Result<usize> {
        unsupported()
    }

    pub fn wait(&self, _timeout: Option<Duration>) -> io::Result<Option<u32>> {
        unsupported()
    }

    pub fn exit(&self, _timeout: Option<Duration>) -> io::Result<Option<Exit>> {
        unsupported()
    }

    pub fn terminate(&self) -> io::Result<()> {
        unsupported()
    }

    pub fn stderr(&self) -> Vec<u8> {
        Vec::new()
    }

    pub fn set_limits(&self, _limits: &Limits) -> io::Result<()> {
        unsupported()
    }
}

pub struct IoCanceller;

impl IoCanceller {
    pub fn for_current_thread() -> io::Result<Self> {
        unsupported()
    }

    pub fn cancel(&self) {}
}

pub mod profile {
    use super::*;

    #[derive(Debug, Clone)]
    pub struct Profile {
        name: String,
    }

    impl Profile {
        pub fn name(&self) -> &str {
            &self.name
        }

        pub fn grant_read_execute(&self, _path: &Path) -> io::Result<()> {
            unsupported()
        }
    }

    pub fn ensure(_name: &str) -> io::Result<Profile> {
        unsupported()
    }

    pub fn remove(_name: &str) -> io::Result<()> {
        unsupported()
    }
}

pub fn handle_count() -> io::Result<u32> {
    unsupported()
}
