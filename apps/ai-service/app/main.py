from contextlib import asynccontextmanager
from collections.abc import AsyncIterator

from fastapi import FastAPI

from app.api.routes.health import router as health_router
from app.clients.rust_backend import RustBackendClient
from app.core.config import settings


@asynccontextmanager
async def lifespan(app: FastAPI) -> AsyncIterator[None]:
    app.state.rust_backend = RustBackendClient(
        base_url=settings.rust_backend_base_url,
        timeout_seconds=settings.rust_backend_timeout_seconds,
    )
    try:
        yield
    finally:
        await app.state.rust_backend.close()


app = FastAPI(
    title=settings.app_name,
    description="AI-powered quantitative research assistant",
    version=settings.app_version,
    lifespan=lifespan,
)

app.include_router(health_router)
