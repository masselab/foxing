use crate::errors::DomainError;
use async_trait::async_trait;
use bytes::Bytes;
use futures_util::stream::BoxStream;
use std::io;
use std::path::PathBuf;

pub type StaticByteStream = BoxStream<'static, Result<Bytes, io::Error>>;
pub type ByteStream<'a> = BoxStream<'a, Result<Bytes, io::Error>>;

#[async_trait]
pub trait FileStorage: Send + Sync {
    async fn save_file(&self, relative_path: &str, stream: ByteStream<'_>) -> Result<u64, DomainError>;
    async fn save_bytes(&self, relative_path: &str, data: &[u8]) -> Result<u64, DomainError>;
    async fn get_file_stream(&self, relative_path: &str) -> Result<StaticByteStream, DomainError>;
    async fn move_file(&self, from_relative_path: &str, to_relative_path: &str) -> Result<(), DomainError>;
    async fn delete_file(&self, relative_path: &str) -> Result<(), DomainError>;
    fn sanitize_path_component(&self, name: &str) -> Result<String, DomainError>;
    fn get_local_path(&self, relative_path: &str) -> Result<PathBuf, DomainError>;
}
