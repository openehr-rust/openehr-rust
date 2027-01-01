"""Send mutated ids, query parameters, headers and bodies to every route of the
running server. A 500 (or any 5xx but 501), a dropped connection or a panic is a
failure. Run by server-test.sh. SEED picks the sequence.
"""

import json, os, random, subprocess, sys, time, uuid, copy, http.client, collections, urllib.parse
BIN, S, token, key, fixture = sys.argv[1:6]
SECONDS = os.environ.get("HTTP_FUZZ_SECONDS", "60")
PORT = 5187
NUL = chr(0)
E = chr(233)
env = dict(os.environ, OPENEHR_PASETO_PUBLIC_KEYS=key, OPENEHR_SQLITE_PATH=f"{S}/db.sqlite", OPENEHR_ACCESS_LOG=f"{S}/access.log",
           OPENEHR_RATE_LIMIT_BURST="1000000", OPENEHR_RATE_LIMIT_PER_SECOND="1000000")
random.seed(int(os.environ.get("SEED", "1")))
comp = json.load(open(fixture))
committer = {"_type": "PARTY_IDENTIFIED", "name": "Dr", "identifiers": [{"id": "clinician-4417"}]}
def call(method, path, body=None, headers=None):
    c = http.client.HTTPConnection("localhost", PORT, timeout=20)
    h = {"Authorization": token, "Content-Type": "application/json"}; h.update(headers or {})
    c.request(method, path, body, h)
    r = c.getresponse(); data = r.read(); c.close()
    return r.status, data
server = subprocess.Popen([BIN, "start", "--port", str(PORT)], env=env, stdout=open(f"{S}/server.log", "w"), stderr=subprocess.STDOUT)
for _ in range(200):
    try:
        if call("GET", "/openehr/v1/metadata")[0] == 200: break
    except Exception: time.sleep(0.05)
B = "/openehr/v1"
ehr = json.loads(call("POST", B + "/ehr", None, {"Prefer": "return=representation"})[1])["ehr_id"]["value"]
container, contribution = str(uuid.uuid4()), str(uuid.uuid4())
version = f"{container}::fz.example::1"
audit = {"system_id": "fz.example", "time_committed": {"value": "2026-07-31T09:10:00Z"},
         "change_type": {"value": "creation", "defining_code": {"terminology_id": {"value": "openehr"}, "code_string": "249"}}, "committer": committer}
contrib = {"uid": {"value": contribution}, "audit": audit, "versions": [{"namespace": "local", "type": "COMPOSITION", "id": {"_type": "OBJECT_VERSION_ID", "value": version}}]}
ver = {"_type": "ORIGINAL_VERSION", "uid": {"value": version}, "data": comp, "commit_audit": audit,
       "lifecycle_state": {"value": "complete", "defining_code": {"terminology_id": {"value": "openehr"}, "code_string": "532"}},
       "contribution": {"namespace": "local", "type": "CONTRIBUTION", "id": {"_type": "HIER_OBJECT_ID", "value": contribution}}}
assert call("POST", f"{B}/ehr/{ehr}/contribution", json.dumps(contrib))[0] == 201
assert call("POST", f"{B}/ehr/{ehr}/composition?contribution={contribution}", json.dumps(ver))[0] == 201
status = json.loads(call("GET", f"{B}/ehr/{ehr}/ehr_status")[1])
status_uid = status.get("uid", {}).get("value", "x")
ids = [ehr, container, version, status_uid, str(uuid.uuid4()), "x", "", "::", "a::b::1", version + "9", container.upper(), "%00", "..", "%2e%2e%2f", E, "-1", "9"*400, "'; DROP TABLE x;--", "1::x::0", version.replace("::1", "::1.1.1"), version.replace("::1", "::99999999999999999999")]
values = ["", "1", "-1", "0", "18446744073709551616", "2026-07-31T09:10:00Z", "2026", "9999-12-31T23:59:60+14:00", "0000-00-00", "a"*3000, "%ff", E, "openEHR-EHR-COMPOSITION.encounter.v1", "%", "'", "true"]
routes = [("GET","/metadata"),("POST","/ehr"),("PUT","/ehr/{e}"),("GET","/ehr/{e}"),("GET","/ehr/{e}/ehr_status"),("PUT","/ehr/{e}/ehr_status"),("GET","/ehr/{e}/ehr_status/{v}"),
 ("GET","/ehr/{e}/versioned_ehr_status"),("GET","/ehr/{e}/versioned_ehr_status/revision_history"),("GET","/ehr/{e}/versioned_ehr_status/version"),("GET","/ehr/{e}/versioned_ehr_status/version/{v}"),
 ("GET","/ehr/{e}/versioned_composition/{c}"),("GET","/ehr/{e}/versioned_composition/{c}/revision_history"),("GET","/ehr/{e}/versioned_composition/{c}/version"),("GET","/ehr/{e}/versioned_composition/{c}/version/{v}"),
 ("POST","/ehr/{e}/contribution"),("GET","/ehr/{e}/composition"),("POST","/ehr/{e}/composition"),("GET","/ehr/{e}/composition/{c}"),("PUT","/ehr/{e}/composition/{c}"),("DELETE","/ehr/{e}/composition/{c}"),
 ("GET","/ehr/{e}/composition/{c}/_history"),("GET","/ehr/{e}/composition/{c}/version/{v}"),("POST","/query/aql"),("GET","/definition/template/adl1.4"),("POST","/definition/template/adl1.4"),("GET","/definition/template/adl1.4/{c}")]
qkeys = ["version_at_time","_count","_offset","archetype_id","contribution","template_id","concept","offset","fetch"]
aql = "SELECT c/name/value FROM EHR e[ehr_id/value=$ehrUid] CONTAINS COMPOSITION c[openEHR-EHR-COMPOSITION.encounter.v1] WHERE c/context/start_time/value > '2020' ORDER BY c/name/value LIMIT 5"
query = {"q": aql, "query_parameters": {"ehrUid": ehr}}
junk = [None, True, -1, 10**30, 1.5, "", "x", E*50, [], {}, [1], {"_type": "DV_TEXT"}, "2026-13-40", "a::b::1", {"value": ""}, {"_type": "BOGUS"}, 1e308]
def nodes(x, path=()):
    yield path
    if isinstance(x, dict):
        for k, v in x.items(): yield from nodes(v, path + (k,))
    elif isinstance(x, list):
        for i, v in enumerate(x): yield from nodes(v, path + (i,))
def mutate(doc):
    d = copy.deepcopy(doc)
    for _ in range(random.choice([1,1,1,2,4])):
        p = random.choice(list(nodes(d)))
        if not p: continue
        try:
            parent = d
            for k in p[:-1]: parent = parent[k]
            r = random.random()
            if r < 0.15: del parent[p[-1]]
            elif r < 0.25 and isinstance(parent, list): parent.append(copy.deepcopy(parent[p[-1]]))
            elif r < 0.4 and isinstance(parent[p[-1]], str): parent[p[-1]] = parent[p[-1]][:random.randrange(len(parent[p[-1]])+1)] + random.choice(["", "'", "::", E, NUL, "Z", "9"*30])
            else: parent[p[-1]] = copy.deepcopy(random.choice(junk))
        except (KeyError, IndexError, TypeError): pass
    return d
def text_mutate(s):
    s = list(s)
    for _ in range(random.randrange(1,6)):
        i = random.randrange(len(s)+1); r = random.random()
        if r < 0.3 and s: del s[min(i, len(s)-1)]
        elif r < 0.6: s.insert(i, random.choice(list("()[]{}/$=<>| ") + [chr(39), chr(34), chr(92), E, NUL]))
        else: s[i:i] = list(random.choice(["NOT ","(", " AND ", "/value", "9"*25, "$p", " OR 1=1", "--"]))
    return "".join(s)
opt = '<?xml version="1.0"?><template xmlns="http://schemas.openehr.org/v1"><template_id><value>t</value></template_id></template>'
seen = collections.Counter(); bad = collections.OrderedDict(); n = 0; t0 = time.time()
while time.time() - t0 < float(SECONDS) and server.poll() is None:
    method, route = random.choice(routes)
    pick = lambda good: good if random.random() < 0.65 else urllib.parse.quote(random.choice(ids), safe="%:")
    path = B + route.replace("{e}", pick(ehr)).replace("{c}", pick(container)).replace("{v}", pick(random.choice([version, status_uid])))
    q = []
    if (route.endswith("composition") and method == "POST") or (route.endswith("composition/{c}") and method == "PUT"):
        q.append(("contribution", contribution if random.random() < 0.8 else random.choice(ids)))
    for _ in range(random.choice([0,0,0,1,1,2])): q.append((random.choice(qkeys), random.choice(values)))
    if q: path += "?" + "&".join(k + "=" + urllib.parse.quote(v, safe="%") for k, v in q)
    body = None
    headers = {}
    if method in ("POST","PUT"):
        if "template" in route:
            body = text_mutate(opt); headers["Content-Type"] = "application/xml"
        else:
            if "aql" in route:
                d = copy.deepcopy(query)
                if random.random() < 0.5: d["q"] = text_mutate(d["q"])
                else: d = mutate(d)
            elif "contribution" in route: d = mutate(contrib)
            elif "composition" in route: d = mutate(ver)
            else: d = mutate(status)
            body = json.dumps(d)
        if random.random() < 0.1: body = text_mutate(body)
        body = body.encode("utf-8", "surrogatepass")
    if random.random() < 0.15:
        headers[random.choice(["If-Match","Prefer","Accept","Content-Type","openehr-item-tag"])] = random.choice(['"x"', 'W/"%s"' % version, '*', '', 'return=representation', 'text/plain', 'application/xml', '"'*3, 'a'*5000, '"%s"' % version])
    elif method == "PUT": headers["If-Match"] = '"%s"' % random.choice([version, status_uid])
    try: code, data = call(method, path, body, headers)
    except Exception as ex: code, data = "conn " + type(ex).__name__, str(ex).encode()
    n += 1; seen[code] += 1
    if not isinstance(code, int) or (code >= 500 and code != 501):
        bad.setdefault((method, route, code), (path[:200], (body or b"")[:700], {k: v[:60] for k, v in headers.items()}, data[:300]))
alive = server.poll() is None
server.kill(); server.wait()
print("requests", n, "alive", alive, dict(sorted(seen.items(), key=str)))
for k, v in list(bad.items())[:12]: print("BAD", k, v)
log = open(f"{S}/server.log", errors="replace").read()
panics = log.count("panicked")
print("panics", panics)
sys.exit(1 if bad or panics or not alive else 0)
