from pathlib import Path

from pydantic import SecretStr
from pydantic_settings import BaseSettings, SettingsConfigDict


PROJECT_ROOT = Path(__file__).resolve().parents[2]


class Settings(BaseSettings):
    model_config = SettingsConfigDict(
        env_file=PROJECT_ROOT / ".env",
        env_file_encoding="utf-8",
        env_prefix="QUANT_AI_",
        extra="ignore",
    )

    app_name: str = "Quant AI Service"
    app_version: str = "0.1.0"

    rust_backend_base_url: str = "http://127.0.0.1:8080"
    rust_backend_timeout_seconds: float = 10.0

    llm_base_url: str | None = None
    llm_api_key: SecretStr | None = None
    llm_model: str | None = None


settings = Settings()
