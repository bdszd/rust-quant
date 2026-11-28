use std::sync::Arc;

use market_data::{CreateDatasetRequest, DatasetOwner, DatasetSource};

use self::ports::DatasetCatalog;

pub mod ports;
pub mod query;

/// 数据集应用服务：负责数据集目录查询和创建，不直接操作数据库。
pub struct DatasetApplicationService {
    catalog: Arc<dyn DatasetCatalog>,
}

impl DatasetApplicationService {
    pub fn new(catalog: Arc<dyn DatasetCatalog>) -> Self {
        Self { catalog }
    }

    pub async fn list_datasets(
        &self,
        user_id: uuid::Uuid,
    ) -> Result<Vec<query::DatasetSummary>, String> {
        self.catalog.list(&user_id.to_string()).await
    }

    /// 创建当前登录用户自己的数据集。
    ///
    /// owner 不从 HTTP 请求读取，而是由认证后的 user_id 在服务端构造。
    pub async fn create_dataset(
        &self,
        user_id: uuid::Uuid,
        name: String,
        source: DatasetSource,
    ) -> Result<query::DatasetSummary, String> {
        let name = name.trim().to_string();
        if name.is_empty() || name.len() > 120 {
            return Err("数据集名称不能为空且不能超过 120 字节".into());
        }

        let id = uuid::Uuid::new_v4().to_string();
        let request = CreateDatasetRequest {
            id: id.clone(),
            name: name.clone(),
            owner: DatasetOwner::User(user_id.to_string()),
            source,
        };

        self.catalog.create(&request).await?;

        Ok(query::DatasetSummary {
            id,
            name,
            rows: 0,
        })
    }
}
