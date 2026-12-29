use std::fmt;

#[derive(Debug, PartialEq, Eq)]
pub enum EngineError {
    MissingResource(String),
    DeviceUnavailable(String),
    CorruptWorld(&'static str),
    StorageUnavailable(String),
    InvalidTransition,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Recovery {
    SupplyResource,
    ReinitializeDevice,
    RestoreBackup,
    RetryStorage,
    FixLifecycle,
}

impl EngineError {
    pub fn recovery(&self) -> Recovery {
        match self {
            Self::MissingResource(_) => Recovery::SupplyResource,
            Self::DeviceUnavailable(_) => Recovery::ReinitializeDevice,
            Self::CorruptWorld(_) => Recovery::RestoreBackup,
            Self::StorageUnavailable(_) => Recovery::RetryStorage,
            Self::InvalidTransition => Recovery::FixLifecycle,
        }
    }
}

impl fmt::Display for EngineError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{self:?} (recovery: {:?})", self.recovery())
    }
}

impl std::error::Error for EngineError {}
