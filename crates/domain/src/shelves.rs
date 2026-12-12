use crate::classification::validated_label;
use crate::entities::{User, UserRole};
use crate::errors::DomainError;
use crate::invalid_input::InputField;
use async_trait::async_trait;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

pub const MAX_SHELF_NAME_CHARS: usize = 128;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "owner_id", rename_all = "snake_case")]
pub enum ShelfOwner {
    Shared,
    Private(Uuid),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Shelf {
    pub id: Uuid,
    pub name: String,
    pub owner: ShelfOwner,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

impl Shelf {
    pub fn new(name: &str, owner: ShelfOwner) -> Result<Self, DomainError> {
        let now = Utc::now();
        Ok(Self {
            id: Uuid::new_v4(),
            name: validated_shelf_name(name)?,
            owner,
            created_at: now,
            updated_at: now,
        })
    }

    pub fn rename(&mut self, name: &str) -> Result<(), DomainError> {
        self.name = validated_shelf_name(name)?;
        self.updated_at = Utc::now();
        Ok(())
    }

    pub fn is_visible_to(&self, user: &User) -> bool {
        match self.owner {
            ShelfOwner::Shared => true,
            ShelfOwner::Private(owner_id) => owner_id == user.id,
        }
    }

    pub fn is_manageable_by(&self, user: &User) -> bool {
        match self.owner {
            ShelfOwner::Shared => user.role == UserRole::Admin,
            ShelfOwner::Private(owner_id) => owner_id == user.id,
        }
    }
}

pub fn validated_shelf_name(raw: &str) -> Result<String, DomainError> {
    validated_label(raw, InputField::ShelfName, MAX_SHELF_NAME_CHARS)
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ShelfSummary {
    #[serde(flatten)]
    pub shelf: Shelf,
    pub book_count: u64,
}

#[async_trait]
pub trait ShelfRepository: Send + Sync {
    async fn insert(&self, shelf: &Shelf) -> Result<(), DomainError>;
    async fn get(&self, id: Uuid) -> Result<Option<Shelf>, DomainError>;
    async fn list_visible_to(&self, user_id: Uuid) -> Result<Vec<ShelfSummary>, DomainError>;
    async fn shelves_holding(&self, book_id: Uuid, user_id: Uuid)
        -> Result<Vec<Uuid>, DomainError>;
    async fn rename(&self, shelf: &Shelf) -> Result<(), DomainError>;
    async fn delete(&self, id: Uuid) -> Result<bool, DomainError>;
    async fn add_book(
        &self,
        shelf_id: Uuid,
        book_id: Uuid,
        added_at: DateTime<Utc>,
    ) -> Result<(), DomainError>;
    async fn remove_book(&self, shelf_id: Uuid, book_id: Uuid) -> Result<bool, DomainError>;
}
