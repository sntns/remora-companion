#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("no usable context")]
    Context,
    #[error("failed to list devices")]
    List,
    #[error("failed to get device {0:?}")]
    Get(String),
    #[error("no device {0:?} in this account")]
    NotFound(String),
    #[error("failed to label device {0:?}")]
    Label(String),
    #[error("failed to get the status of device {0:?}")]
    Status(String),
    #[error(
        "the account keeps no connection state of its devices to read the status of {0:?} \
         from: ask the platform now with --live"
    )]
    NoStatusShadow(String),
    #[error("failed to delete device {0:?}")]
    Delete(String),
    #[error("failed to list factory devices")]
    ListFactory,
    #[error("failed to get factory device {0:?}")]
    GetFactory(String),
    #[error("no factory device {0:?} made by this account")]
    FactoryNotFound(String),
    #[error("failed to delete factory device {0:?}")]
    DeleteFactory(String),
}

pub type Result<T> = std::result::Result<T, error_stack::Report<Error>>;
