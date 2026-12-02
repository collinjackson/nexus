//! Gateway's project routes. Each path is named once here. The caller sends the call with its own transport.

/// `GET`: the organization's projects. A Gateway that keeps projects off, or is older, answers 404.
pub const LIST: &str = "/v1/projects";
