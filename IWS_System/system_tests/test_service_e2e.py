"""system_tests/test_service_e2e.py — end-to-end contract of an isolated `iws-system serve`.

Starts the real backend on a throw-away deployment (temporary profile copy, free loopback port,
temporary workspace) and checks the launch/session contract the Auto Work log and the UI connection
layer rely on (IWS_UI_IPP_backend_connection, INV §1/§3, TECH §8):

- `serve` prints a fresh one-time launch link and `Press Ctrl+C to stop.`;
- `/api/v1/health` reports `status: ready` without a session;
- `/api/v1/runtime` requires the session cookie;
- `POST /api/v1/auth/bootstrap {token}` consumes the launch token once and sets `iws_session`;
- the authenticated `/api/v1/runtime` lists the four agent channels on the deterministic offline
  model.

Set `IWS_SYSTEM_SKIP_SERVE_TESTS=1` to skip these tests.
"""

from __future__ import annotations

import json
import unittest

import system_cli


class ServiceEndToEndTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        system_cli.require_system_executable()
        system_cli.skip_when_serve_tests_disabled()
        cls.deployment = system_cli.isolated_deployment()
        cls.service = system_cli.start_service(cls.deployment.config)
        if not system_cli.wait_for_service_ready(cls.service, 30.0):
            output = cls.service.output()
            cls.service.stop()
            cls.deployment.cleanup()
            raise AssertionError("isolated iws-system serve did not become ready:\n" + output)

    @classmethod
    def tearDownClass(cls):
        service = getattr(cls, "service", None)
        if service is not None:
            service.stop()
        deployment = getattr(cls, "deployment", None)
        if deployment is not None:
            deployment.cleanup()

    def test_bootstrap_then_runtime_and_one_time_token(self):
        origin = self.service.origin
        token = self.service.token
        self.assertTrue(token, "launch link has no token")

        status, body, headers = system_cli.http_post_json(
            origin + "/api/v1/auth/bootstrap", {"token": token})
        self.assertEqual(status, 200, body)
        self.assertTrue(json.loads(body).get("authenticated"))
        set_cookie = system_cli.header_value(headers, "Set-Cookie")
        self.assertIsNotNone(set_cookie, "bootstrap did not set the session cookie")
        self.assertIn("iws_session=", set_cookie)
        self.assertIn("HttpOnly", set_cookie)
        cookie_pair = set_cookie.split(";", 1)[0]

        status, body, _ = system_cli.http_get(origin + "/api/v1/runtime", cookie=cookie_pair)
        self.assertEqual(status, 200, body)
        runtime = json.loads(body)
        self.assertCountEqual(runtime.get("channels", []), list(system_cli.AGENT_KINDS))
        self.assertEqual(runtime.get("default_channel"), "copilot")
        self.assertEqual(runtime.get("provider"), "deterministic")
        self.assertEqual(runtime.get("model"), "offline")
        self.assertTrue(runtime.get("model_profiles"), "no model profile in runtime info")

        # The launch token is one-time: replaying it must be refused.
        status, body, _ = system_cli.http_post_json(
            origin + "/api/v1/auth/bootstrap", {"token": token})
        self.assertEqual(status, 401, body)
        self.assertIn("UI_BOOTSTRAP_INVALID", body)

        # A bogus session cookie is refused too.
        status, body, _ = system_cli.http_get(origin + "/api/v1/runtime",
                                              cookie="iws_session=not-a-session")
        self.assertEqual(status, 401, body)

    def test_health_endpoint_reports_ready(self):
        status, body, _ = system_cli.http_get(self.service.origin + "/api/v1/health")
        self.assertEqual(status, 200, body)
        self.assertEqual(json.loads(body), {"status": "ready"})

    def test_protected_route_requires_session(self):
        status, body, _ = system_cli.http_get(self.service.origin + "/api/v1/runtime")
        self.assertEqual(status, 401, body)

    def test_serve_prints_fresh_launch_link(self):
        self.assertIn("IWS local interface: http://127.0.0.1:", self.service.output())
        self.assertIn("Press Ctrl+C to stop.", self.service.output())
        self.assertTrue(self.service.launch_url.startswith("http://127.0.0.1:"))
        self.assertIn(f":{self.deployment.port}/", self.service.launch_url)
        self.assertIn("#token=", self.service.launch_url)


if __name__ == "__main__":
    unittest.main()
