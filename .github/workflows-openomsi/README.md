# openOMSI's workflows, switched off

GitHub runs only what is in `.github/workflows`. These are openOMSI 0.3.62's workflows as they
were: they publish to openOMSI's servers, stores and website and need its secrets, so SolverOMSI
keeps them for reference only. To use one, copy it to `.github/workflows`, and first take out
the steps that sign, deploy or publish.
