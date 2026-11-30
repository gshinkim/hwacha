"""Exported from Hwacha: reproduces the current time course."""
import tellurium_nitro as te

model = """
model m
 J1: S1 -> S2; k1*S1
 S1 = 10; S2 = 0; k1 = 0.3
end

"""

r = te.loada(model)
r.timeCourseSelections = ['time', '[S1]', '[S2]', 'J1']
result = r.simulate(0.0, 5.0, 51)
r.plot(result)
