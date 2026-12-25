use super::*;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PlatformRequest {
    pub id: u32,
    pub operation: String,
    pub payload: Value,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct PlatformEvent {
    pub id: u32,
    pub operation: String,
    pub value: Value,
    pub error: Option<String>,
    pub bytes: Vec<u8>,
}
