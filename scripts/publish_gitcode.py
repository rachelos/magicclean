"""Mirror GitHub releases (all tags) to a GitCode repository.

Repository resolution (generic, works in any repository):
  - Source repo priority: --source-repo > SOURCE_REPO env >
    GITHUB_REPOSITORY env (set automatically in GitHub Actions) >
    the `origin` remote URL of the current git checkout.
  - GitCode destination: --repo > GITCODE_REPO env > same owner/name as the
    source repo.

GitCode API notes:
  - Releases are created via POST /repos/{owner}/{repo}/releases. If a tag is
    missing, GitCode creates it from `target_commitish` (or the default branch).
  - Attachments use a presigned URL: GET .../releases/{tag}/upload_url returns
    {url, headers}; the file bytes are then uploaded with HTTP PUT to `url`.
  - Deleting an attachment is tag-based:
    DELETE .../releases/{tag}/attach_files/{attach_file_id}.

Usage:
  python scripts/publish_gitcode.py                          # mirror every release
  python scripts/publish_gitcode.py --tag v1.0.0             # mirror one tag
  python scripts/publish_gitcode.py --source-repo a/b --repo c/d

Environment:
  GITCODE_TOKEN   GitCode personal access token (repo/release permissions)
  GITHUB_TOKEN    Optional GitHub token for a higher API rate limit
  SOURCE_REPO     GitHub source repo owner/name (optional, auto-detected)
  GITCODE_REPO    GitCode destination repo owner/name (default: same as source)
  RELEASE_TAG     Optional single tag, same as --tag
"""

from __future__ import annotations

import argparse
import json
import os
import re
import shutil
import subprocess
import sys
import time
from pathlib import Path
from tempfile import TemporaryDirectory
from urllib import error, parse, request

GITHUB_API = "https://api.github.com"
GITCODE_API = "https://api.gitcode.com/api/v5"
USER_AGENT = "publish-gitcode"
PUT_TIMEOUT = 1800
DOWNLOAD_TIMEOUT = 1800


def _loads(body: bytes):
    if not body:
        return None
    try:
        return json.loads(body.decode("utf-8", errors="replace"))
    except (ValueError, UnicodeDecodeError):
        return {"message": body.decode("utf-8", errors="replace")[:300]}


def _quote(value) -> str:
    return parse.quote(str(value), safe="")


def _normalize_repo(value) -> str:
    """Normalize 'owner/repo' from a plain string or a github.com URL."""
    value = str(value or "").strip()
    if not value:
        return ""
    match = re.search(r"github\.com[/:]+([^/\s]+)/([^/\s]+?)(?:\.git)?/?\s*$", value)
    if match:
        return f"{match.group(1)}/{match.group(2)}"
    return value.strip("/")


def _detect_source_repo(cli_value: str | None) -> str:
    """Resolve the GitHub source repo: CLI > env vars > git remote origin."""
    for candidate in (cli_value, os.environ.get("SOURCE_REPO"),
                      os.environ.get("GITHUB_REPOSITORY")):
        repo = _normalize_repo(candidate)
        if repo and "/" in repo:
            return repo
    # Last resort: parse the origin remote of the current checkout
    try:
        out = subprocess.run(
            ["git", "config", "--get", "remote.origin.url"],
            capture_output=True, text=True, timeout=10,
        )
        if out.returncode == 0:
            repo = _normalize_repo(out.stdout)
            if repo and "/" in repo:
                return repo
    except (OSError, subprocess.SubprocessError):
        pass
    return ""


def api_request(method: str, path: str, token: str, payload=None, timeout: int = 60):
    """Call the GitCode API. Returns (status_code, parsed_json_or_dict)."""
    url = f"{GITCODE_API}{path}"
    if "access_token=" not in url:
        url += ("&" if "?" in url else "?") + f"access_token={token}"
    data = None
    headers = {"User-Agent": USER_AGENT}
    if payload is not None:
        data = json.dumps(payload).encode("utf-8")
        headers["Content-Type"] = "application/json"
    req = request.Request(url, data=data, headers=headers, method=method)
    try:
        with request.urlopen(req, timeout=timeout) as resp:
            return resp.status, _loads(resp.read())
    except error.HTTPError as exc:
        return exc.code, _loads(exc.read()) or {"message": str(exc)}
    except error.URLError as exc:
        raise RuntimeError(f"GitCode API unreachable: {exc.reason}") from exc


def github_request(path: str, token: str, timeout: int = 60):
    """Call the GitHub API. Returns (status_code, parsed_json_or_dict)."""
    url = f"{GITHUB_API}{path}"
    headers = {"User-Agent": USER_AGENT, "Accept": "application/vnd.github+json"}
    if token:
        headers["Authorization"] = f"Bearer {token}"
    req = request.Request(url, headers=headers, method="GET")
    try:
        with request.urlopen(req, timeout=timeout) as resp:
            return resp.status, _loads(resp.read())
    except error.HTTPError as exc:
        return exc.code, _loads(exc.read()) or {"message": str(exc)}
    except error.URLError as exc:
        raise RuntimeError(f"GitHub API unreachable: {exc.reason}") from exc


def list_github_releases(repo: str, token: str):
    """Return every non-draft release from the GitHub repository."""
    releases = []
    for page in range(1, 101):
        status, data = github_request(
            f"/repos/{repo}/releases?per_page=100&page={page}", token
        )
        if status != 200 or not isinstance(data, list):
            raise RuntimeError(f"listing GitHub releases failed: HTTP {status}: {data}")
        releases.extend(r for r in data if isinstance(r, dict) and not r.get("draft"))
        if len(data) < 100:
            break
    return releases


def gitcode_default_branch(repo: str, token: str) -> str:
    """Used as target_commitish when GitCode needs to create a missing tag."""
    status, data = api_request("GET", f"/repos/{repo}", token)
    if status == 200 and isinstance(data, dict) and data.get("default_branch"):
        return str(data["default_branch"])
    print(f"[gitcode] WARNING: could not resolve default branch ({status}: {data}); using master")
    return "master"


def get_or_create_release(repo: str, release: dict, token: str, target_commitish: str,
                          source_repo: str = ""):
    """Return (existed, release_data) for the GitCode release of this tag."""
    tag = release["tag_name"]
    repo_name = repo.rsplit("/", 1)[-1]
    if release.get("name"):
        name = release["name"]
    else:
        name = f"{repo_name} {tag}"
    if release.get("body"):
        body = release["body"]
    elif source_repo:
        body = f"Mirror of https://github.com/{source_repo}/releases/tag/{tag}"
    else:
        body = f"Release {tag}"

    status, data = api_request("GET", f"/repos/{repo}/releases/tags/{_quote(tag)}", token)
    if status == 200 and isinstance(data, dict) and (data.get("id") or data.get("tag_name")):
        print(f"[gitcode] release {tag} exists (id={data.get('id')})")
        patch_status, _ = api_request(
            "PATCH",
            f"/repos/{repo}/releases/{_quote(tag)}",
            token,
            payload={"tag_name": tag, "name": name, "body": body},
        )
        if patch_status not in (200, 201):
            print(f"[gitcode] WARNING: updating release metadata failed: HTTP {patch_status}")
        return True, data
    if status not in (200, 404):
        raise RuntimeError(f"checking release {tag} failed: HTTP {status}: {data}")

    payload = {
        "tag_name": tag,
        "name": name,
        "body": body,
        "target_commitish": target_commitish,
    }
    status, data = api_request("POST", f"/repos/{repo}/releases", token, payload=payload)
    if status not in (200, 201) or not isinstance(data, dict):
        message = str(data)
        if "image repository" in message or "镜像仓库" in message:
            message += (
                "\nHint: the GitCode target repo is a mirror (imported) repository. "
                "Mirror repos are synced from the source platform and reject API write "
                "operations such as release creation. Fix: recreate the repo as a regular "
                "(non-imported) repo on gitcode.com, or disable/remove the mirror link in "
                "the repo settings, then re-run."
            )
        raise RuntimeError(f"creating release {tag} failed: HTTP {status}: {message}")
    print(f"[gitcode] created release {tag}")
    return False, data


def _attachment_id(asset) -> str | None:
    if not isinstance(asset, dict):
        return None
    for key in ("id", "attach_file_id", "attachment_id", "asset_id"):
        value = asset.get(key)
        if value not in (None, ""):
            return str(value)
    return None


def existing_assets(repo: str, tag: str, release_data: dict, token: str):
    """Return (name -> attachment_id, all_existing_names).

    GitCode docs omit the attachment id from release responses, but some API
    versions include it. A second lookup is attempted before giving up on a
    replacement, because deletion requires the numeric attachment id.
    """
    assets = release_data.get("assets") or []
    ids: dict[str, str] = {}
    names: set[str] = set()
    for asset in assets:
        if isinstance(asset, dict) and asset.get("name"):
            names.add(str(asset["name"]))
            aid = _attachment_id(asset)
            if aid:
                ids[str(asset["name"])] = aid

    if any(name not in ids for name in names):
        status, detail = api_request("GET", f"/repos/{repo}/releases/{_quote(tag)}", token)
        if status == 200 and isinstance(detail, dict):
            for asset in detail.get("assets") or []:
                if isinstance(asset, dict) and asset.get("name"):
                    aid = _attachment_id(asset)
                    if aid:
                        ids[str(asset["name"])] = aid
    return ids, names


def delete_attachment(repo: str, tag: str, attachment_id: str, token: str):
    """Delete an old same-name attachment. Returns (ok, message)."""
    status, data = api_request(
        "DELETE",
        f"/repos/{repo}/releases/{_quote(tag)}/attach_files/{_quote(attachment_id)}",
        token,
    )
    if status in (200, 204):
        return True, ""
    detail = data if isinstance(data, dict) else {}
    msg = detail.get("message") or detail.get("error") or str(data)
    return False, f"HTTP {status}: {msg}"


def upload_url(repo: str, tag: str, filename: str, token: str):
    """Request the presigned upload URL and headers for one attachment."""
    query = parse.urlencode({"file_name": filename})
    status, data = api_request(
        "GET", f"/repos/{repo}/releases/{_quote(tag)}/upload_url?{query}", token
    )
    if status != 200 or not isinstance(data, dict) or not data.get("url"):
        raise RuntimeError(f"getting upload URL for {filename} failed: HTTP {status}: {data}")
    return str(data["url"]), data.get("headers") or {}


def put_file(url: str, headers: dict, filepath: Path):
    """PUT raw file bytes to the presigned object-storage URL."""
    req_headers = {str(k): str(v) for k, v in headers.items() if k.lower() != "content-length"}
    req_headers["Content-Length"] = str(filepath.stat().st_size)
    try:
        with filepath.open("rb") as handle:
            req = request.Request(url, data=handle, headers=req_headers, method="PUT")
            with request.urlopen(req, timeout=PUT_TIMEOUT) as resp:
                if resp.status in (200, 201, 204):
                    return True, f"HTTP {resp.status}"
                return False, f"HTTP {resp.status}"
    except error.HTTPError as exc:
        detail = _loads(exc.read()) or {}
        msg = detail.get("message") if isinstance(detail, dict) else str(detail)
        return False, f"HTTP {exc.code}: {msg or exc}"
    except error.URLError as exc:
        return False, f"network error: {exc.reason}"


def download_asset(url: str, dest: Path, token: str):
    """Stream a GitHub release asset to a local temporary file."""
    headers = {"User-Agent": USER_AGENT, "Accept": "application/octet-stream"}
    if token:
        headers["Authorization"] = f"Bearer {token}"
    cache_busted = url + ("&" if "?" in url else "?") + f"ts={int(time.time())}"
    try:
        with request.urlopen(
            request.Request(cache_busted, headers=headers, method="GET"),
            timeout=DOWNLOAD_TIMEOUT,
        ) as resp, dest.open("wb") as handle:
            shutil.copyfileobj(resp, handle)
    except error.HTTPError as exc:
        raise RuntimeError(f"HTTP {exc.code} downloading {dest.name}") from exc
    except error.URLError as exc:
        raise RuntimeError(f"network error downloading {dest.name}: {exc.reason}") from exc


def mirror_release(repo: str, release: dict, token: str, github_token: str,
                   target_commitish: str, source_repo: str = ""):
    """Mirror one GitHub release. Returns a list of (filename, error) failures."""
    tag = release["tag_name"]
    failures = []
    with TemporaryDirectory(prefix="gitcode-mirror-") as tmpdir:
        downloaded = []
        for asset in release.get("assets") or []:
            if not isinstance(asset, dict) or not asset.get("name"):
                continue
            name = str(asset["name"])
            url = asset.get("browser_download_url")
            if not url:
                failures.append((name, "missing browser_download_url"))
                continue
            dest = Path(tmpdir) / name
            try:
                download_asset(url, dest, github_token)
            except RuntimeError as exc:
                failures.append((name, str(exc)))
                continue
            downloaded.append(dest)

        if failures:
            return failures

        try:
            _, release_data = get_or_create_release(
                repo, release, token, target_commitish, source_repo
            )
            ids, names = existing_assets(repo, tag, release_data, token)
        except RuntimeError as exc:
            return [("<release>", str(exc))]

        for path in downloaded:
            if path.name in ids:
                ok, msg = delete_attachment(repo, tag, ids[path.name], token)
                if not ok:
                    failures.append((path.name, f"deleting old attachment failed: {msg}"))
                    continue
                print(f"[gitcode] removed old attachment {path.name}")
            elif path.name in names:
                print(
                    f"[gitcode] WARNING: skip {path.name}: GitCode did not return its "
                    "attachment id, so the old file cannot be replaced"
                )
                continue
            try:
                url, headers = upload_url(repo, tag, path.name, token)
            except RuntimeError as exc:
                failures.append((path.name, str(exc)))
                continue
            ok, msg = put_file(url, headers, path)
            if ok:
                print(f"[gitcode] uploaded {path.name} ({path.stat().st_size / 1024 / 1024:.1f} MB)")
            else:
                failures.append((path.name, msg))
    return failures


def main(argv=None) -> int:
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--source-repo", default=None,
                    help="GitHub source repo (owner/name); auto-detected when omitted")
    ap.add_argument("--repo", default=None,
                    help="GitCode destination repo (owner/name); defaults to the source repo")
    ap.add_argument("--tag", default=os.environ.get("RELEASE_TAG", ""))
    args = ap.parse_args(argv)

    token = os.environ.get("GITCODE_TOKEN", "").strip()
    if not token:
        print("ERROR: GITCODE_TOKEN environment variable is not set")
        print("Create a GitCode personal access token with repo/release permissions,")
        print("then add it as the repo secret 'GITCODE_TOKEN'.")
        return 1
    github_token = os.environ.get("GITHUB_TOKEN") or os.environ.get("GH_TOKEN") or ""

    source_repo = _detect_source_repo(args.source_repo)
    if not source_repo:
        print("ERROR: cannot detect the GitHub source repository.")
        print("Pass --source-repo owner/name, or set SOURCE_REPO / GITHUB_REPOSITORY.")
        return 1
    gitcode_repo = _normalize_repo(args.repo or os.environ.get("GITCODE_REPO", "")) or source_repo

    try:
        releases = list_github_releases(source_repo, github_token)
        if args.tag:
            releases = [r for r in releases if r.get("tag_name") == args.tag]
            if not releases:
                print(f"ERROR: release tag '{args.tag}' not found in {source_repo}")
                return 1
        if not releases:
            print(f"ERROR: no releases found in {source_repo}")
            return 1
        target_commitish = gitcode_default_branch(gitcode_repo, token)
    except RuntimeError as exc:
        print(f"ERROR: {exc}")
        return 1

    failures = []
    for release in releases:
        tag = release.get("tag_name") or "<unknown>"
        print(f"[gitcode] mirroring release {tag} ...")
        for name, msg in mirror_release(gitcode_repo, release, token, github_token,
                                        target_commitish, source_repo):
            failures.append((tag, name, msg))

    if failures:
        for tag, name, msg in failures:
            print(f"ERROR: {tag}/{name}: {msg}")
        return 1

    print(f"[gitcode] {len(releases)} release(s) mirrored to https://gitcode.com/{gitcode_repo}")
    return 0


if __name__ == "__main__":
    sys.exit(main())