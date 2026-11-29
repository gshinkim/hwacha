"""Deterministic large benchmark models: branched Michaelis-Menten networks with feedback.
Usage: python3 tests/gen_bench_models.py  -> tests/bench_models/net_<n>_<seed>.ant"""
import pathlib, random
OUT = pathlib.Path(__file__).resolve().parent / "bench_models"

def model(n, seed):
    r = random.Random(seed)
    L = [f"// {n}-species branched MM network, seed {seed}", "const X0; X0 = 10;"]
    L.append(f"J0: X0 -> S1; v0*X0/(1 + S{n}/Ki);  v0 = 1; Ki = 5;")  # end-product feedback
    for i in range(1, n + 1):
        L.append(f"D{i}: S{i} -> ; kd{i}*S{i}; kd{i} = {r.uniform(0.05, 0.2):.4f};")
        if i < n:
            L.append(f"J{i}: S{i} -> S{i+1}; Vm{i}*S{i}/(Km{i} + S{i}); Vm{i} = {r.uniform(0.5, 2):.4f}; Km{i} = {r.uniform(0.5, 5):.4f};")
        if i > 10 and r.random() < 0.3:  # side branch back into the chain
            j = r.randint(1, i - 5)
            L.append(f"B{i}: S{i} -> S{j}; kb{i}*S{i}; kb{i} = {r.uniform(0.01, 0.05):.4f};")
        L.append(f"S{i} = {r.uniform(0, 1):.4f};")
    return "\n".join(L) + "\n"

OUT.mkdir(exist_ok=True)
for n, seed in [(250, 1), (250, 2), (500, 1), (500, 2), (1000, 1)]:
    (OUT / f"net_{n}_{seed}.ant").write_text(model(n, seed))
print(sorted(p.name for p in OUT.glob("*.ant")))
