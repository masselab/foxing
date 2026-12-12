use crate::entities::{page_count, PageRequest};
use crate::errors::DomainError;
use async_trait::async_trait;
use uuid::Uuid;

pub const INDEX_PAGE_SIZE: u32 = 100;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IndexKind {
    Authors,
    Series,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IndexEntry {
    pub id: Uuid,
    pub name: String,
    pub book_count: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IndexPage {
    pub entries: Vec<IndexEntry>,
    pub total: u64,
    pub page: u32,
    pub per_page: u32,
}

impl IndexPage {
    pub fn page_count(&self) -> u32 {
        page_count(self.total, self.per_page)
    }
}

#[async_trait]
pub trait CatalogIndexRepository: Send + Sync {
    async fn page(&self, kind: IndexKind, request: PageRequest) -> Result<IndexPage, DomainError>;
    async fn entry(&self, kind: IndexKind, id: Uuid) -> Result<Option<IndexEntry>, DomainError>;
}
