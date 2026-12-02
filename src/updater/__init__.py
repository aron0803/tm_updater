"""Updater microservice - manages package updates for Test Matrix."""

import sys

__version__ = "1.5.2"


def get_version() -> str:
    """
    Return the version string.
    In development (running from source), returns 'develop version'.
    In production (frozen EXE), returns the hardcoded __version__.
    """
    if getattr(sys, "frozen", False) or "__compiled__" in globals():
        return __version__
    return "develop version"
