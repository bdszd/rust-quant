use async_trait::async_trait;
use market_data::CreateDatasetRequest;

use super::query::DatasetSummary;

/// 数据集目录能力。具体数据从 PostgreSQL 获取。
#[async_trait]
pub trait DatasetCatalog: Send + Sync {
    async fn list(&self, user_id: &str) -> Result<Vec<DatasetSummary>, String>;

    /// 创建数据集元信息；所有权由应用层确定。
    async fn create(&self, request: &CreateDatasetRequest) -> Result<(), String>;
}
