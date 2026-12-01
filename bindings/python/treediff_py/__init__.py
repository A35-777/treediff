"""Python bindings for Treediff via the native treediff_ffi C-ABI library."""

from __future__ import annotations

import ctypes
import json
import os
import sys
from pathlib import Path
from typing import Any, Optional


def _find_library() -> Path:
    if sys.platform == "win32":
        lib_name = "treediff_ffi.dll"
    elif sys.platform == "darwin":
        lib_name = "libtreediff_ffi.dylib"
    else:
        lib_name = "libtreediff_ffi.so"

    env_path = os.environ.get("TREEDIFF_FFI_LIB")
    if env_path and Path(env_path).is_file():
        return Path(env_path)

    here = Path(__file__).resolve().parent
    candidates = [
        here / lib_name,
        here.parents[2] / "target" / "release" / lib_name,
        here.parents[2] / "target" / "debug" / lib_name,
    ]
    for c in candidates:
        if c.is_file():
            return c
    raise FileNotFoundError(f"Could not locate {lib_name}; build treediff-ffi with cargo build --release")


class TreediffEngine:
    """In-process structural diff engine backed by native Rust FFI."""

    def __init__(self, lib_path: Optional[str | Path] = None) -> None:
        resolved = Path(lib_path) if lib_path else _find_library()
        self._lib = ctypes.CDLL(str(resolved))
        self._lib.treediff_diff_json.argtypes = [ctypes.c_char_p, ctypes.c_char_p, ctypes.c_char_p]
        self._lib.treediff_diff_json.restype = ctypes.c_void_p
        self._lib.treediff_free_string.argtypes = [ctypes.c_void_p]
        self._lib.treediff_free_string.restype = None

    def diff(self, left_src: str, right_src: str, language: Optional[str] = None) -> dict[str, Any]:
        lang_b = language.encode("utf-8") if language else None
        ptr = self._lib.treediff_diff_json(
            left_src.encode("utf-8"),
            right_src.encode("utf-8"),
            lang_b,
        )
        if not ptr:
            raise RuntimeError("treediff_diff_json returned null")
        try:
            raw = ctypes.cast(ptr, ctypes.c_char_p).value
            if raw is None:
                raise RuntimeError("treediff_diff_json returned empty pointer")
            return json.loads(raw.decode("utf-8"))
        finally:
            self._lib.treediff_free_string(ptr)


def diff_strings(left_src: str, right_src: str, language: Optional[str] = None) -> dict[str, Any]:
    return TreediffEngine().diff(left_src, right_src, language=language)
