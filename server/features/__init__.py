"""Feature registry: every module in this package exports HANDLERS = {"area.verb": fn(ctx, payload) -> JSON-able}.
The WebSocket server, the MCP server and scripts all dispatch through this one dict."""
import importlib
import pkgutil

HANDLERS = {}
for _m in pkgutil.iter_modules(__path__):
    _mod = importlib.import_module(f"{__name__}.{_m.name}")
    for _k, _fn in getattr(_mod, "HANDLERS", {}).items():
        assert _k not in HANDLERS, f"duplicate handler {_k}"
        HANDLERS[_k] = _fn
