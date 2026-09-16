use domain::{Device, DeviceKind, DeviceRepository, DomainError};
use std::sync::Arc;
use uuid::Uuid;

pub struct ListDevicesUseCase {
    device_repo: Arc<dyn DeviceRepository>,
}

impl ListDevicesUseCase {
    pub fn new(device_repo: Arc<dyn DeviceRepository>) -> Self {
        Self { device_repo }
    }

    pub async fn execute(&self) -> Result<Vec<Device>, DomainError> {
        self.device_repo.list_all().await
    }
}

pub struct CreateDeviceUseCase {
    device_repo: Arc<dyn DeviceRepository>,
}

impl CreateDeviceUseCase {
    pub fn new(device_repo: Arc<dyn DeviceRepository>) -> Self {
        Self { device_repo }
    }

    pub async fn execute(
        &self,
        name: impl Into<String>,
        email: impl Into<String>,
        kind: DeviceKind,
    ) -> Result<Device, DomainError> {
        let device = Device::new(name, email, kind)?;
        self.device_repo.insert(&device).await?;
        Ok(device)
    }
}

pub struct DeleteDeviceUseCase {
    device_repo: Arc<dyn DeviceRepository>,
}

impl DeleteDeviceUseCase {
    pub fn new(device_repo: Arc<dyn DeviceRepository>) -> Self {
        Self { device_repo }
    }

    pub async fn execute(&self, id: Uuid) -> Result<bool, DomainError> {
        self.device_repo.delete(id).await
    }
}
