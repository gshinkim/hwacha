"""Exported from Hwacha: reproduces the current time course."""
import tellurium_nitro as te

model = """
model feedback
  compartment cell = 2;
  species S1 in cell, S2 in cell, S3 in cell;
  $X0 in cell; $X1 in cell;
  J0: $X0 -> S1; VM1*(X0 - S1/Keq1)/(1 + X0 + S1 + S3^h);
  J1: S1 -> S2; (10*S1 - 2*S2)/(1 + S1 + S2);
  J2: S2 -> S3; (10*S2 - 2*S3)/(1 + S2 + S3);
  J3: S3 -> $X1; V4*S3/(KS4 + S3);
  X0 = 10; X1 = 0; S1 = 0; S2 = 0; S3 = 0;
  VM1 = 10; Keq1 = 10; h = 10; V4 = 2.5; KS4 = 0.5;
end
/* @layout {"S1": [100, 50], "S2": [200, 50], "S3": [300, 50]} */
// docstring \"\"\" survives

"""

r = te.loada(model)
r.timeCourseSelections = ['time', '[S1]', '[S3]', '[X0]', 'VM1', 'cell']
result = r.simulate(0.0, 10.0, 101)
r.plot(result)
