"""Two servers on one database race to amend one composition. Exactly one of each
round may win; the rest must be told so (409 or 412), and none answered 500. Run
by server-test.sh.
"""

import collections, threading
import json, os, subprocess, sys, time, uuid, copy, urllib.request, urllib.error

BIN, S, token, key, fixture = sys.argv[1:6]
env = dict(os.environ, OPENEHR_PASETO_PUBLIC_KEYS=key, OPENEHR_SQLITE_PATH=f"{S}/db.sqlite",
           OPENEHR_RATE_LIMIT_BURST="1000000", OPENEHR_RATE_LIMIT_PER_SECOND="1000000")
composition = json.load(open(fixture))
committer = {"_type": "PARTY_IDENTIFIED", "name": "Dr", "identifiers": [{"id": "clinician-4417"}]}

def change(code):
    return {"value": {"249": "creation", "251": "modification"}[code],
            "defining_code": {"terminology_id": {"value": "openehr"}, "code_string": code}}

def start_on(port):
    p = subprocess.Popen([BIN, "start", "--port", str(port)], env=env, stdout=open(f"{S}/server{port}.log", "a"), stderr=subprocess.STDOUT)
    for _ in range(200):
        try:
            if urllib.request.urlopen(urllib.request.Request(f"http://localhost:{port}/openehr/v1/metadata", headers={"Authorization": token}), timeout=2).status == 200: return p
        except Exception: pass
        time.sleep(0.05)
    raise SystemExit("no server: " + open(f"{S}/server{port}.log").read()[-1500:])

def call_on(port, method, path, body=None, headers=None):
    r = urllib.request.Request(f"http://localhost:{port}/openehr/v1" + path, method=method, data=None if body is None else json.dumps(body).encode())
    r.add_header("Authorization", token); r.add_header("Content-Type", "application/json")
    for k, v in (headers or {}).items(): r.add_header(k, v)
    try:
        with urllib.request.urlopen(r, timeout=30) as a: return a.status, a.read()
    except urllib.error.HTTPError as e: return e.code, e.read()

ports = [5183, 5184]
servers = [start_on(p) for p in ports]
s, body = call_on(5183, "POST", "/ehr", None, {"Prefer": "return=representation"})
ehr = json.loads(body)["ehr_id"]["value"]
seen = collections.Counter(); bad = []; winners = collections.Counter(); samples = {}

def prepare(port, container, n, mark):
    version = f"{container}::crash.example::{n}"
    contribution = str(uuid.uuid4())
    audit = {"system_id": "crash.example", "time_committed": {"value": "2026-07-31T09:10:00Z"}, "change_type": change("249" if n == 1 else "251"), "committer": committer}
    s, body = call_on(port, "POST", f"/ehr/{ehr}/contribution", {"uid": {"value": contribution}, "audit": audit,
        "versions": [{"namespace": "local", "type": "COMPOSITION", "id": {"_type": "OBJECT_VERSION_ID", "value": version}}]})
    seen["contribution %s" % s] += 1
    if s >= 500: samples.setdefault(s, body[:300])
    data = copy.deepcopy(composition); data["name"] = {"value": mark}
    v = {"_type": "ORIGINAL_VERSION", "uid": {"value": version}, "data": data, "commit_audit": audit,
         "lifecycle_state": {"value": "complete", "defining_code": {"terminology_id": {"value": "openehr"}, "code_string": "532"}},
         "contribution": {"namespace": "local", "type": "CONTRIBUTION", "id": {"_type": "HIER_OBJECT_ID", "value": contribution}}}
    if n > 1: v["preceding_version_uid"] = {"value": f"{container}::crash.example::{n-1}"}
    return s, contribution, v

for round_ in range(150):
    container = str(uuid.uuid4())
    s, contribution, v = prepare(5183, container, 1, "first")
    s, body = call_on(5183, "POST", f"/ehr/{ehr}/composition?contribution={contribution}", v)
    seen["create %s" % s] += 1
    if s != 201: bad.append(("create", s, body[:200])); continue
    racers = [prepare(ports[i % 2], container, 2, f"racer-{i}") for i in range(8)]
    results = [None] * 8
    gate = threading.Barrier(8)
    def race(i):
        _, contribution, v = racers[i]
        gate.wait()
        try:
            results[i] = call_on(ports[i % 2], "PUT", f"/ehr/{ehr}/composition/{container}?contribution={contribution}", v, {"If-Match": f'"{container}::crash.example::1"'})
        except Exception as e:
            results[i] = ("conn", str(e).encode())
    ts = [threading.Thread(target=race, args=(i,)) for i in range(8)]
    for t in ts: t.start()
    for t in ts: t.join()
    won = [i for i, r in enumerate(results) if r[0] == 200]
    winners[len(won)] += 1
    for r in results:
        seen["update %s" % r[0]] += 1
        if r[0] not in (200, 409, 412): samples.setdefault(r[0], r[1][:300])
    s, body = call_on(5184, "GET", f"/ehr/{ehr}/composition/{container}/_history")
    items = json.loads(body).get("items", []) if s == 200 else []
    if len(items) != 2 or (len(won) == 1 and json.loads(call_on(5184, "GET", f"/ehr/{ehr}/composition/{container}")[1])["name"]["value"] != f"racer-{won[0]}"):
        bad.append(("history", s, len(items), won))
    r = subprocess.run([BIN, "task", "verify", f"container:{container}"], env=env, capture_output=True, text=True)
    if r.returncode != 0: bad.append(("verify", (r.stdout + r.stderr)[-200:]))
for p in servers: p.kill(); p.wait()
print("winners per round", dict(winners)); print(dict(sorted(seen.items()))); print("bad", len(bad), bad[:3]); print("samples", samples)
sys.exit(1 if bad or samples or set(winners) != {1} else 0)
