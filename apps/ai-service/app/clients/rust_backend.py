from typing import Any

import httpx


class RustBackendClient:
    """HTTP client for communicating with the Rust backend."""

    def __init__(
        self,
        base_url: str,
        timeout_seconds: float = 10.0,
        transport: httpx.AsyncBaseTransport | None = None,
    ) -> None:
        self._client = httpx.AsyncClient(
            base_url=base_url.rstrip("/"),
            timeout=timeout_seconds,
            transport=transport,
        )

    async def get_health(self) -> dict[str, Any]:
        response = await self._client.get("/api/health")
        response.raise_for_status()
        return response.json()

    async def close(self) -> None:
        await self._client.aclose()
