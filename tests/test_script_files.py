"""Project script folder: save/list/read/delete, run writes files into the folder, names cannot escape it.
Run: python3 tests/test_script_files.py"""
import os, sys, tempfile, pathlib
os.environ["HWACHA_PROJECTS"] = tempfile.mkdtemp()
sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent.parent / "server"))
from features import scripts as S

class Ctx:
    source = "A -> B; k*A; k = 0.5; A = 10"
    cancelled = False
    def progress(self, _): pass

c, P = Ctx(), {"project": "7"}
S.save(c, {**P, "name": "fit.py", "code": "print(1)"})
assert [f["name"] for f in S.files(c, P)["files"]] == ["fit.py"]
assert S.read(c, {**P, "name": "fit.py"})["text"] == "print(1)"
r = S.run(c, {**P, "name": "make.py", "code": "import numpy as np\nnp.savetxt('out.csv', rr.simulate(0, 2, 3), delimiter=',')\n"})
assert r["exitCode"] == 0, r
names = {f["name"]: f["kind"] for f in S.files(c, P)["files"]}
assert names == {"fit.py": "script", "make.py": "script", "out.csv": "output"}, names
assert "," in S.read(c, {**P, "name": "out.csv"})["text"]
for bad in ["../x.py", "/etc/passwd", ".hidden.py", "a/b.py", ""]:
    try: S.read(c, {**P, "name": bad}); raise SystemExit(f"accepted {bad!r}")
    except (ValueError, FileNotFoundError): pass
assert S.project_dir({"project": "../../etc"}).startswith(os.environ["HWACHA_PROJECTS"])
S.delete(c, {**P, "name": "fit.py"})
assert "fit.py" not in {f["name"] for f in S.files(c, P)["files"]}
print("script files OK")
