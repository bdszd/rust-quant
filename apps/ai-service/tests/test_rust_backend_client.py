import asyncio

import httpx

from app.clients.rust_backend import RustBackendClient


def test_get_health_calls_rust_backend_health_endpoint() -> None:
    async def run_test() -> None:
        def handler(request: httpx.Request) -> httpx.Response:
            assert request.method == "GET"
            assert request.url.path == "/api/health"
            return httpx.Response(200, json={"status": "ok"})

        client = RustBackendClient(
            base_url="http://rust-backend.test",
            transport=httpx.MockTransport(handler),
        )

        try:
            result = await client.get_health()
            assert result == {"status": "ok"}
        finally:
            await client.close()

    asyncio.run(run_test())
