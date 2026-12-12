use chrono::Utc;
use domain::{
    BookRepository, DomainError, Shelf, ShelfOwner, ShelfRepository, ShelfSummary, User, UserRole,
};
use std::sync::Arc;
use uuid::Uuid;

pub struct ShelvesForBook {
    pub shelves: Vec<ShelfSummary>,
    pub holding: Vec<Uuid>,
}

pub struct ManageShelvesUseCase {
    shelves: Arc<dyn ShelfRepository>,
    books: Arc<dyn BookRepository>,
}

fn shelf_not_found(id: Uuid) -> DomainError {
    DomainError::NotFound(format!("Shelf '{id}' not found"))
}

impl ManageShelvesUseCase {
    pub fn new(shelves: Arc<dyn ShelfRepository>, books: Arc<dyn BookRepository>) -> Self {
        Self { shelves, books }
    }

    pub async fn list(&self, viewer: &User) -> Result<Vec<ShelfSummary>, DomainError> {
        self.shelves.list_visible_to(viewer.id).await
    }

    pub async fn list_for_book(
        &self,
        viewer: &User,
        book_id: Uuid,
    ) -> Result<ShelvesForBook, DomainError> {
        self.existing_book(book_id).await?;
        Ok(ShelvesForBook {
            shelves: self.shelves.list_visible_to(viewer.id).await?,
            holding: self.shelves.shelves_holding(book_id, viewer.id).await?,
        })
    }

    pub async fn visible(&self, viewer: &User, id: Uuid) -> Result<Shelf, DomainError> {
        self.shelves
            .get(id)
            .await?
            .filter(|shelf| shelf.is_visible_to(viewer))
            .ok_or_else(|| shelf_not_found(id))
    }

    pub async fn create(
        &self,
        actor: &User,
        name: &str,
        shared: bool,
    ) -> Result<Shelf, DomainError> {
        let owner = if shared {
            if actor.role != UserRole::Admin {
                return Err(DomainError::AuthorizationError(
                    "Only admins can create shared shelves".to_string(),
                ));
            }
            ShelfOwner::Shared
        } else {
            ShelfOwner::Private(actor.id)
        };
        let shelf = Shelf::new(name, owner)?;
        self.shelves.insert(&shelf).await?;
        Ok(shelf)
    }

    pub async fn rename(&self, actor: &User, id: Uuid, name: &str) -> Result<Shelf, DomainError> {
        let mut shelf = self.manageable(actor, id).await?;
        shelf.rename(name)?;
        self.shelves.rename(&shelf).await?;
        Ok(shelf)
    }

    pub async fn delete(&self, actor: &User, id: Uuid) -> Result<(), DomainError> {
        self.manageable(actor, id).await?;
        if self.shelves.delete(id).await? {
            Ok(())
        } else {
            Err(shelf_not_found(id))
        }
    }

    pub async fn add_book(&self, actor: &User, id: Uuid, book_id: Uuid) -> Result<(), DomainError> {
        self.manageable(actor, id).await?;
        self.existing_book(book_id).await?;
        self.shelves.add_book(id, book_id, Utc::now()).await
    }

    pub async fn remove_book(
        &self,
        actor: &User,
        id: Uuid,
        book_id: Uuid,
    ) -> Result<(), DomainError> {
        self.manageable(actor, id).await?;
        if self.shelves.remove_book(id, book_id).await? {
            Ok(())
        } else {
            Err(DomainError::NotFound(format!(
                "Book '{book_id}' is not on shelf '{id}'"
            )))
        }
    }

    async fn manageable(&self, actor: &User, id: Uuid) -> Result<Shelf, DomainError> {
        let shelf = self.visible(actor, id).await?;
        if shelf.is_manageable_by(actor) {
            Ok(shelf)
        } else {
            Err(DomainError::AuthorizationError(
                "Only admins can change shared shelves".to_string(),
            ))
        }
    }

    async fn existing_book(&self, book_id: Uuid) -> Result<(), DomainError> {
        self.books
            .get_by_id(book_id)
            .await?
            .map(|_| ())
            .ok_or_else(|| DomainError::NotFound(format!("Book '{book_id}' not found")))
    }
}
