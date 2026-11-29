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
# deleting a project removes its whole folder, and nothing outside the projects directory
root = os.environ["HWACHA_PROJECTS"]
outside = pathlib.Path(root).parent / "keep_me"; outside.mkdir(exist_ok=True)
os.symlink(outside, os.path.join(root, "link"))
assert S.delete_project(c, P) == {"deleted": "7", "existed": True} and not os.path.exists(os.path.join(root, "7"))
assert S.delete_project(c, P)["existed"] is False
for bad in [{"project": ""}, {"project": "link"}]:
    try: S.delete_project(c, bad); raise SystemExit(f"accepted {bad!r}")
    except ValueError: pass
assert outside.is_dir()
S.delete_project(c, {"project": "../.."})  # sanitised to a child name; the parent survives
assert os.path.isdir(root) and outside.is_dir()
print("script files OK")
