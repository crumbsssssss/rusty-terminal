"""Runs on GitHub for every issue made with Velora's `submit` (see .github/workflows/community.yml).

It scans the zip with Velora's own scanner and writes the result under the issue. When the label
"approved" is added, it puts the entry into community/list.json, which Velora's community pages show.
Everything in the issue is written by strangers: it is only ever read as text, never run.
"""

import json
import os
import re
import subprocess
import sys
import urllib.request

LINK = r"https://github\.com/user-attachments/files/\d+/[A-Za-z0-9._-]+\.zip"
KINDS = ("project", "plugin", "extension")
LIST = "community/list.json"
MOST = 25 * 1024 * 1024


def read_issue(issue):
    """The title, kind, description and link in an issue. Raises ValueError with what is missing."""
    body = issue["body"] or ""
    kind = re.search(r"\*\*Kind:\*\*[ \t]*(\w+)", body)
    about = re.search(r"\*\*Description:\*\*[ \t]*(\S.*)", body)
    link = re.search(LINK, body)
    title = issue["title"].removeprefix("[community]").strip()[:50]
    if not kind or kind[1].lower() not in KINDS:
        raise ValueError("The line **Kind:** has to say project, plugin or extension.")
    if not about or not title:
        raise ValueError("It needs a title, and a description after **Description:**.")
    if not link:
        raise ValueError("There is no zip file yet. Edit your text and drag the zip into it.")
    return {"kind": kind[1].lower(), "title": title, "description": about[1].strip()[:300], "author": issue["user"]["login"], "url": link[0], "issue": issue["number"]}


def gh(*args, **more):
    return subprocess.run(["gh", *args], check=True, capture_output=True, text=True, encoding="utf-8", **more).stdout


def main():
    with open(os.environ["GITHUB_EVENT_PATH"], encoding="utf-8") as file:
        event = json.load(file)
    repo, number = os.environ["GITHUB_REPOSITORY"], str(event["issue"]["number"])
    approved = event["action"] == "labeled"

    def comment(text):
        gh("issue", "comment", number, "--repo", repo, "--body-file", "-", input=text)

    def not_yet(text):
        comment(text)
        if approved:
            gh("issue", "edit", number, "--repo", repo, "--remove-label", "approved")
        sys.exit()

    # The issue as it is now, which may be newer than the event.
    issue = json.loads(gh("api", f"repos/{repo}/issues/{number}"))
    try:
        entry = read_issue(issue)
    except ValueError as why:
        not_yet(str(why))

    with urllib.request.urlopen(entry["url"], timeout=60) as answer:
        data = answer.read(MOST + 1)
    with open("submission.zip", "wb") as file:
        file.write(data)
    gh("release", "download", "--repo", repo, "--pattern", "*.exe", "--output", "velora.exe", "--clobber")
    out = subprocess.run([os.path.abspath("velora.exe"), "--scan", "submission.zip", entry["kind"]], capture_output=True, text=True, encoding="utf-8", timeout=300)
    report = json.loads(out.stdout)
    found = "\n".join(report["found"][:40]) or "nothing"
    title = {"safe": "No known dangers found", "careful": "No known dangers, but look at what it does", "blocked": "Blocked"}[report["level"]]
    result = f"**Language:** {report.get('language', 'not known')}\n**Scan: {title}**\n```\n{found}\n```\nSHA-256: {report['sha256']}"

    if report["level"] == "blocked":
        not_yet(result + "\n\nFix this, then edit your text and drag in the new zip.")
    if not approved:
        comment(result + "\n\nCrumbs will look at it next.")
        return

    # Only the exact file that was scanned before the approval counts, not one swapped in since.
    comments = json.loads(gh("api", f"repos/{repo}/issues/{number}/comments?per_page=100"))
    scans = [c["body"] for c in comments if c["user"]["login"] == "github-actions[bot]" and "SHA-256: " in c["body"]]
    if not scans or f"SHA-256: {report['sha256']}" not in scans[-1]:
        not_yet(result + "\n\nThe file changed since the last scan. Look at it again before approving.")

    with open(LIST, encoding="utf-8") as file:
        entries = [old for old in json.load(file) if old["issue"] != entry["issue"]]
    entries.insert(0, {**entry, "sha256": report["sha256"], "language": report.get("language", "")})
    with open(LIST, "w", encoding="utf-8", newline="\n") as file:
        json.dump(entries, file, indent=2, ensure_ascii=False)
        file.write("\n")
    git = lambda *args: subprocess.run(["git", "-c", "user.name=github-actions[bot]", "-c", "user.email=41898282+github-actions[bot]@users.noreply.github.com", *args], check=True)
    git("add", LIST)
    if subprocess.run(["git", "diff", "--cached", "--quiet"]).returncode:
        git("commit", "-m", f"Community: add #{number}")
        git("push")
    comment("Approved! It's in Velora's community list now (it can take 5 minutes to show).")
    gh("issue", "close", number, "--repo", repo)


if __name__ == "__main__":
    main()
