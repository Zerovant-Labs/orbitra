#![no_std]

use soroban_sdk::{contract, contracterror, contractimpl};

#[contracterror]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[repr(u32)]
pub enum Error {
    Unavailable = 14,
}

#[contract]
pub struct Foundation;

#[contractimpl]
impl Foundation {
    /// An inert entrypoint for toolchain and artifact checks.
    pub fn foundation_status() -> Result<(), Error> {
        Err(Error::Unavailable)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_foundation_invocation() {
        assert_eq!(Foundation::foundation_status(), Err(Error::Unavailable));
    }
}
