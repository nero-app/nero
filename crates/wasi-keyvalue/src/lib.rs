use std::sync::Arc;

use wasmtime::Result;
use wasmtime::component::{HasData, Resource, ResourceTable, ResourceTableError};

pub use self::generated::wasi::keyvalue::store::KeyResponse;
pub use self::generated::wasi::*;

mod generated {
    wasmtime::component::bindgen!({
        path: "wit",
        world: "libnero:wasi-keyvalue/bindings",
        imports: { default: async | tracing | trappable },
        with: {
            "wasi:keyvalue/store.bucket": crate::OpenBucket,
        },
        trappable_error_type: {
            "wasi:keyvalue/store.error" => crate::Error,
        },
    });
}

#[derive(Debug)]
pub enum Error {
    NoSuchStore,
    AccessDenied,
    Other(String),
}

impl From<ResourceTableError> for Error {
    fn from(err: ResourceTableError) -> Self {
        Self::Other(err.to_string())
    }
}

#[async_trait::async_trait]
pub trait Store: Send + Sync {
    async fn open(&self, identifier: &str) -> Result<Arc<dyn Bucket>, Error>;
}

#[async_trait::async_trait]
pub trait Bucket: Send + Sync {
    async fn get(&self, key: &str) -> Result<Option<Vec<u8>>, Error>;

    async fn set(&self, key: &str, value: Vec<u8>) -> Result<(), Error>;

    async fn delete(&self, key: &str) -> Result<(), Error>;

    async fn exists(&self, key: &str) -> Result<bool, Error>;

    async fn list_keys(&self, cursor: Option<&str>) -> Result<KeyResponse, Error>;
}

pub struct KeyValueCtx {
    store: Arc<dyn Store>,
}

impl KeyValueCtx {
    pub fn new(store: Arc<dyn Store>) -> Self {
        Self { store }
    }
}

#[doc(hidden)]
pub struct OpenBucket(Arc<dyn Bucket>);

pub struct KeyValue<'a> {
    ctx: &'a KeyValueCtx,
    table: &'a mut ResourceTable,
}

impl<'a> KeyValue<'a> {
    pub fn new(ctx: &'a KeyValueCtx, table: &'a mut ResourceTable) -> Self {
        Self { ctx, table }
    }
}

impl keyvalue::store::Host for KeyValue<'_> {
    async fn open(&mut self, identifier: String) -> Result<Resource<OpenBucket>, Error> {
        let bucket = self.ctx.store.open(&identifier).await?;
        Ok(self.table.push(OpenBucket(bucket))?)
    }

    fn convert_error(&mut self, err: Error) -> Result<keyvalue::store::Error> {
        Ok(match err {
            Error::NoSuchStore => keyvalue::store::Error::NoSuchStore,
            Error::AccessDenied => keyvalue::store::Error::AccessDenied,
            Error::Other(msg) => keyvalue::store::Error::Other(msg),
        })
    }
}

impl keyvalue::store::HostBucket for KeyValue<'_> {
    async fn get(
        &mut self,
        bucket: Resource<OpenBucket>,
        key: String,
    ) -> Result<Option<Vec<u8>>, Error> {
        let bucket = Arc::clone(&self.table.get(&bucket)?.0);
        bucket.get(&key).await
    }

    async fn set(
        &mut self,
        bucket: Resource<OpenBucket>,
        key: String,
        value: Vec<u8>,
    ) -> Result<(), Error> {
        let bucket = Arc::clone(&self.table.get(&bucket)?.0);
        bucket.set(&key, value).await
    }

    async fn delete(&mut self, bucket: Resource<OpenBucket>, key: String) -> Result<(), Error> {
        let bucket = Arc::clone(&self.table.get(&bucket)?.0);
        bucket.delete(&key).await
    }

    async fn exists(&mut self, bucket: Resource<OpenBucket>, key: String) -> Result<bool, Error> {
        let bucket = Arc::clone(&self.table.get(&bucket)?.0);
        bucket.exists(&key).await
    }

    async fn list_keys(
        &mut self,
        bucket: Resource<OpenBucket>,
        cursor: Option<String>,
    ) -> Result<KeyResponse, Error> {
        let bucket = Arc::clone(&self.table.get(&bucket)?.0);
        bucket.list_keys(cursor.as_deref()).await
    }

    async fn drop(&mut self, bucket: Resource<OpenBucket>) -> wasmtime::Result<()> {
        self.table.delete(bucket)?;
        Ok(())
    }
}

pub trait KeyValueView {
    fn keyvalue(&mut self) -> KeyValue<'_>;
}

pub fn add_to_linker<T: KeyValueView + Send + 'static>(
    l: &mut wasmtime::component::Linker<T>,
) -> Result<()> {
    keyvalue::store::add_to_linker::<T, HasKeyValue>(l, T::keyvalue)
}

pub struct HasKeyValue;
impl HasData for HasKeyValue {
    type Data<'a> = KeyValue<'a>;
}
