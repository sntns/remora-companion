#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("no usable context")]
    Context,
    #[error("failed to read the monitoring data of device {0:?}")]
    Read(String),
    /// The role (or the login, without one) has no access to the time
    /// series store: say who was refused and what to do about it.
    #[error(
        "not allowed to read monitoring data: context {context:?} acts as {}, which has no \
         access to the time series store (bucket {bucket:?}). Ask an admin of the account to \
         grant it, or use a context that has it (`rmra -c <context> monitor ...`)",
        match role {
            Some(role) => format!("role {role:?}"),
            None => "its login (no role)".to_owned(),
        }
    )]
    Denied {
        bucket: String,
        context: String,
        role: Option<String>,
    },
    #[error("no monitoring data for device {0:?}")]
    NoData(String),
    #[error("device {device:?} reports no {document:?} document")]
    NoDocument { device: String, document: String },
}

pub type Result<T> = std::result::Result<T, error_stack::Report<Error>>;

#[cfg(test)]
mod tests {
    use super::Error;

    #[test]
    fn a_refusal_names_the_role_refused() {
        let denied = |role: Option<&str>| {
            Error::Denied {
                bucket: "remora-device".into(),
                context: "support".into(),
                role: role.map(Into::into),
            }
            .to_string()
        };
        assert!(
            denied(Some("support-admin")).starts_with(
                "not allowed to read monitoring data: context \"support\" acts as role \
                 \"support-admin\", which has no access"
            ),
            "{}",
            denied(Some("support-admin"))
        );
        assert!(denied(None).contains("acts as its login (no role)"));
    }
}
