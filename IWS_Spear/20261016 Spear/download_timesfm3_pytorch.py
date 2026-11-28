"""Download the full google/timesfm-3.0-pytorch Hugging Face repo to a local folder.

Re-running the script resumes interrupted downloads and skips files already complete.
"""

import os
import sys

from huggingface_hub import snapshot_download

REPO_ID = "google/timesfm-3.0-pytorch"
LOCAL_DIR = r"G:\20261016 TimesFM-3"


def main() -> None:
    sys.stdout.reconfigure(encoding="utf-8", errors="replace")
    os.makedirs(LOCAL_DIR, exist_ok=True)
    print(f"Downloading {REPO_ID} -> {LOCAL_DIR}")
    path = snapshot_download(
        repo_id=REPO_ID,
        repo_type="model",
        local_dir=LOCAL_DIR,
        token=os.environ.get("HF_TOKEN") or None,
        max_workers=8,
    )
    print(f"Done. Files are in: {path}")


if __name__ == "__main__":
    main()
