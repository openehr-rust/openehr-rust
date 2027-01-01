"""Kill the service while it commits, restart it, and check that every commit it
acknowledged is still there and every hash chain verifies. Run by kill-test.sh.

SIGKILL ends the process, not the machine: it says nothing about power loss.
"""

import json, os, random, signal, subprocess, sys, threading, time, uuid, copy, urllib.request, urllib.error

BIN, S, token, key, fixture = sys.argv[1:6]
random.seed(int(os.environ.get("KILL_TEST_SEED", "7")))
ROUNDS = int(os.environ.get("KILL_TEST_ROUNDS", "25"))
PORT = 5183
B = f"http://localhost:{PORT}/openehr/v1"
env = dict(os.environ, OPENEHR_PASETO_PUBLIC_KEYS=key, OPENEHR_SQLITE_PATH=f"{S}/db.sqlite",
           OPENEHR_RATE_LIMIT_BURST="100000", OPENEHR_RATE_LIMIT_PER_SECOND="100000")
composition = json.load(open(fixture))
committer = {"_type": "PARTY_IDENTIFIED", "name": "Dr", "identifiers": [{"id": "clinician-4417"}]}

def call(method, path, body=None, headers=None):
    r = urllib.request.Request(B + path, method=method, data=None if body is None else json.dumps(body).encode())
    r.add_header("Authorization", token)
    r.add_header("Content-Type", "application/json")
    for k, v in (headers or {}).items(): r.add_header(k, v)
    try:
        with urllib.request.urlopen(r, timeout=10) as a: return a.status, a.read(), dict(a.headers)
    except urllib.error.HTTPError as e: return e.code, e.read(), dict(e.headers)

def start():
    p = subprocess.Popen([BIN, "start", "--port", str(PORT)], env=env, stdout=open(f"{S}/server.log", "a"), stderr=subprocess.STDOUT)
    for _ in range(200):
        try:
            if call("GET", "/metadata")[0] == 200: return p
        except Exception: pass
        time.sleep(0.05)
    raise SystemExit("server did not start: " + open(f"{S}/server.log").read()[-2000:])

def change(code):
    return {"value": {"249": "creation", "251": "modification"}[code],
            "defining_code": {"terminology_id": {"value": "openehr"}, "code_string": code}}

def commit(ehr, container, n, mark):
    version = f"{container}::crash.example::{n}"
    contribution = str(uuid.uuid4())
    audit = {"system_id": "crash.example", "time_committed": {"value": "2026-07-31T09:10:00Z"},
             "change_type": change("249" if n == 1 else "251"), "committer": committer}
    s, body, _ = call("POST", f"/ehr/{ehr}/contribution", {"uid": {"value": contribution}, "audit": audit,
        "versions": [{"namespace": "local", "type": "COMPOSITION", "id": {"_type": "OBJECT_VERSION_ID", "value": version}}]})
    if s != 201: raise RuntimeError(f"contribution {s} {body[:300]}")
    data = copy.deepcopy(composition); data["name"] = {"value": mark}
    v = {"_type": "ORIGINAL_VERSION", "uid": {"value": version}, "data": data, "commit_audit": audit,
         "lifecycle_state": {"value": "complete", "defining_code": {"terminology_id": {"value": "openehr"}, "code_string": "532"}},
         "contribution": {"namespace": "local", "type": "CONTRIBUTION", "id": {"_type": "HIER_OBJECT_ID", "value": contribution}}}
    if n == 1:
        s, body, _ = call("POST", f"/ehr/{ehr}/composition?contribution={contribution}", v)
        ok = s == 201
    else:
        v["preceding_version_uid"] = {"value": f"{container}::crash.example::{n-1}"}
        s, body, _ = call("PUT", f"/ehr/{ehr}/composition/{container}?contribution={contribution}", v,
                          {"If-Match": f'"{container}::crash.example::{n-1}"'})
        ok = s == 200
    if not ok: raise RuntimeError(f"commit {n} {s} {body[:300]}")
    return version

acked = {}      # version uid -> (ehr, container, mark)
attempted = {}  # the same, for commits sent and not answered
errors = []

def worker(ehr, stop):
    while not stop.is_set():
        container, n = str(uuid.uuid4()), 1
        while n <= 6 and not stop.is_set():
            mark = f"{container[:8]}-{n}"
            version = f"{container}::crash.example::{n}"
            attempted[version] = (ehr, container, mark)
            try: commit(ehr, container, n, mark)
            except RuntimeError as e: errors.append(str(e)); return
            except Exception: return   # the server was killed
            acked[version] = attempted[version]
            n += 1

server = start()
ehrs = []
for _ in range(3):
    s, body, _ = call("POST", "/ehr", None, {"Prefer": "return=representation"})
    ehrs.append(json.loads(body)["ehr_id"]["value"])
lost, wrong, unverified, unacked_present = [], [], [], 0
for round_ in range(ROUNDS):
    stop = threading.Event()
    before = set(acked)
    ts = [threading.Thread(target=worker, args=(ehrs[i % 3], stop)) for i in range(6)]
    for t in ts: t.start()
    time.sleep(random.uniform(0.02, 1.0))
    server.send_signal(signal.SIGKILL); server.wait()
    stop.set()
    for t in ts: t.join()
    server = start()
    new = set(acked) - before
    for version in new:
        ehr, container, mark = acked[version]
        s, body, _ = call("GET", f"/ehr/{ehr}/composition/{version}")
        if s != 200: lost.append((round_, version, s))
        elif json.loads(body)["name"]["value"] != mark: wrong.append((round_, version))
    containers = {acked[v][1] for v in new} | {attempted[v][1] for v in set(attempted) - set(acked)}
    for container in containers:
        r = subprocess.run([BIN, "task", "verify", f"container:{container}"], env=env, capture_output=True, text=True)
        out = r.stdout + r.stderr
        held = sum(1 for v in acked if acked[v][1] == container)
        counted = int(out.split(" versions,")[0].rsplit(" ", 1)[-1]) if " versions," in out else 0
        empty = "NOT intact: Empty" in out and held == 0
        if not empty and (r.returncode != 0 or counted < held):
            unverified.append((round_, container, r.returncode, out.strip()[-200:]))
    for version in set(attempted) - set(acked):
        ehr = attempted[version][0]
        if call("GET", f"/ehr/{ehr}/composition/{version}")[0] == 200: unacked_present += 1
    attempted = dict(acked)
    if errors or lost or wrong: break
server.send_signal(signal.SIGKILL); server.wait()
print("rounds", round_ + 1, "acknowledged", len(acked), "lost", len(lost), "wrong", len(wrong),
      "unverified", len(unverified), "committed-but-unanswered", unacked_present, "errors", len(errors))
for x in (errors[:3] + lost[:3] + wrong[:3] + unverified[:3]): print(x)
sys.exit(1 if errors or lost or wrong or unverified or not acked else 0)
