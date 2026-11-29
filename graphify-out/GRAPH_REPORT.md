# Graph Report - SB_Workspace  (2026-11-28)

## Corpus Check
- 368 files · ~494,457 words
- Verdict: corpus is large enough that graph structure adds value.
- Unclassified: 133 file(s) not represented in the graph (top: .css 70, .ant 42, (none) 6)

## Summary
- 3147 nodes · 7946 edges · 156 communities (111 shown, 45 thin omitted)
- Extraction: 98% EXTRACTED · 2% INFERRED · 0% AMBIGUOUS · INFERRED: 157 edges (avg confidence: 0.86)
- Token cost: 0 input · 0 output

## Graph Freshness
- Built from commit: `874db0a1`
- Run `git rev-parse HEAD` and compare to check if the graph is stale.
- Run `graphify update .` after code changes (no API cost).

## Community Hubs (Navigation)
- pathway.py
- ai.py
- calibration_data.py
- Hwacha MCP server
- val_bioreceipt.py
- val_modelmri.py
- annotate.py
- mcp_server.py
- val_bioproof.py
- val_biobit.py
- val_structure.py
- c_child
- time
- __init__.py
- AntimonyGrammarListener
- Session
- os
- AppDelegate
- Ctx
- Ctx
- CoreGraphics
- core.py
- val_ratelaws.py
- Ctx
- calibration.py
- ResultsTabbedPanel.tsx
- swap-engine.sh
- Server
- sys
- export.py
- project.tsx
- test_calibration.py
- test_export.py
- generatePlotParameters.ts
- Ctx
- dev.sh
- package-mac.sh
- AntimonyGrammarParser
- jotai
- settings.ts
- ValidationWorkspace.tsx
- ParameterScanPanel.tsx
- AnnotationContext
- hwacha/package.json
- useProjectActions
- PathwayWorkspace.tsx
- AiChat.tsx
- AppMenubar.tsx
- savedData.ts
- DataStep.tsx
- IconButton
- SymbolTableVisitor.ts
- ModelContext
- devDependencies
- SlidersPanel.tsx
- ResultsStep.tsx
- OVERVIEW.md
- graphPresets.ts
- overlays.ts
- AtomContext
- VariableGroup.tsx
- ScriptWorkspace.tsx
- CopasiWorker.ts
- StartPanel.test.tsx
- vitest
- ChatPanel.tsx
- GraphSettingsPanel.tsx
- AntimonyGrammarLexer
- SrcRange
- taskPool.ts
- features/db.ts
- sharedPanelTests.tsx
- Small_stmtContext
- ModelSemanticChecker.ts
- ErrorVisitor.ts
- Simulator.ts
- RunStep.tsx
- Ctx
- Inspector.tsx
- compilerOptions
- dependencies
- AppStatusBar.tsx
- saving.ts
- AntimonyProgramAnalyzer
- CalibrationWorkspace.tsx
- compilerOptions
- RootContext
- TaskPool
- test_ai.py
- Toolbar.tsx
- WorkerPool
- biomodels.ts
- SteadyStateTablePanel.tsx
- ProjectSection.tsx
- components/Toast.tsx
- FileSystemWorker.ts
- LibSbmlSimWorker.ts
- Getting Started
- AppBridge.tsx
- scripts
- .call
- EventContext
- ReactionContext
- e2e_mcp_app.py
- Calibration engine (`server/features/calibration.py`)
- Features
- SteadyState3DPanel.tsx
- ExamplesPanel.tsx
- clsx
- mockToast.tsx
- Model_notesContext
- results/v1.ts
- Reaction_nameContext
- antimony-language/package.json
- simulators.bench.ts
- Model_annotationContext
- vitestSetup.ts
- Hwacha
- DeclarationContext
- AssignmentContext
- Decl_modifiersContext
- InteractionContext
- Rate_ruleContext
- SpeciesContext
- vite.config.ts
- AntimonyGrammarParser.ts
- IconButton.tsx
- ExpressionsContext
- Func_callContext
- Init_paramsContext
- Event_delayContext
- New_annotContext
- AntimonyGrammarVisitor
- Simple_stmtContext
- Event_trigger_listContext
- Species_listContext
- main.tsx
- Annot_listContext
- MockWorkerPort
- tsconfig.antlr.json
- launcher.py
- Benchmarks: RoadRunner Nitro vs libRoadRunner
- ProjectName.tsx
- how to modify change saved data
- WorkspaceProvider
- OpenAIModel.ts
- features/taskPool.test.ts
- export/logic.test.ts
- echarts-gl.d.ts
- gen_bench_models.py
- tsconfig.json
- manual/README.md

## God Nodes (most connected - your core abstractions)
1. `AntimonyGrammarListener` - 155 edges
2. `AntimonyGrammarVisitor` - 110 edges
3. `jotai` - 78 edges
4. `AntimonyGrammarParser` - 67 edges
5. `react` - 66 edges
6. `vitest` - 54 edges
7. `IconButton()` - 45 edges
8. `Server` - 29 edges
9. `useToast()` - 28 edges
10. `AntimonyProgramAnalyzer` - 28 edges

## Surprising Connections (you probably didn't know these)
- `Rules for every agent` --references--> `IconButton()`  [INFERRED]
  docs/CONTRACTS.md → hwacha/src/components/IconButton.tsx
- `Rules for every agent` --references--> `Tooltip()`  [INFERRED]
  docs/CONTRACTS.md → hwacha/src/components/Tooltip.tsx
- `App tools: drive the open Hwacha window` --references--> `name()`  [INFERRED]
  docs/MCP.md → hwacha/src/nitro/hoverNames.ts
- `Headless tools (fallback when the app is closed)` --references--> `log()`  [INFERRED]
  docs/MCP.md → server/mcp_server.py
- `Hwacha MCP server` --references--> `Session`  [INFERRED]
  docs/MCP.md → server/nitro_server.py

## Import Cycles
- 3-file cycle: `hwacha/src/globals/layout.ts -> hwacha/src/globals/project.tsx -> hwacha/src/globals/simulation.ts -> hwacha/src/globals/layout.ts`
- 3-file cycle: `hwacha/src/globals/layout.ts -> hwacha/src/globals/project.tsx -> hwacha/src/globals/slider.ts -> hwacha/src/globals/layout.ts`
- 4-file cycle: `hwacha/src/globals/layout.ts -> hwacha/src/globals/project.tsx -> hwacha/src/globals/model.ts -> hwacha/src/globals/slider.ts -> hwacha/src/globals/layout.ts`
- 4-file cycle: `hwacha/src/globals/layout.ts -> hwacha/src/globals/project.tsx -> hwacha/src/globals/simulation.ts -> hwacha/src/globals/slider.ts -> hwacha/src/globals/layout.ts`
- 5-file cycle: `hwacha/src/globals/layout.ts -> hwacha/src/globals/project.tsx -> hwacha/src/globals/saving.ts -> hwacha/src/globals/model.ts -> hwacha/src/globals/slider.ts -> hwacha/src/globals/layout.ts`
- 5-file cycle: `hwacha/src/globals/layout.ts -> hwacha/src/globals/project.tsx -> hwacha/src/globals/simulation.ts -> hwacha/src/globals/model.ts -> hwacha/src/globals/slider.ts -> hwacha/src/globals/layout.ts`

## Communities (156 total, 45 thin omitted)

### Community 0 - "pathway.py"
Cohesion: 0.08
Nodes (47): Pathway (`pathway.*`, module `server/features/pathway.py`), roadrunner_nitro, _add_reaction(), _add_species(), _all(), _annotate(), _annotations(), apply_ops() (+39 more)

### Community 1 - "ai.py"
Cohesion: 0.11
Nodes (35): AI (`ai.*`, module `server/features/ai.py`), _antimony(), chat(), chat_anthropic(), chat_cli(), emit(), chat_openai(), claude_command() (+27 more)

### Community 2 - "calibration_data.py"
Cohesion: 0.14
Nodes (24): csv, _cell(), _col_index(), _date_styles(), map_one(), model_targets(), _norm(), parse_data() (+16 more)

### Community 3 - "Hwacha MCP server"
Cohesion: 0.10
Nodes (15): App bridge (AI drives the open Hwacha window like a person), Hwacha — shared contracts, Layout, Rules for every agent, Token discipline (mandatory, added mid-run), Add to Claude Code, Add to Codex, App tools: drive the open Hwacha window (+7 more)

### Community 4 - "val_bioreceipt.py"
Cohesion: 0.18
Nodes (22): scipy_optimize, _add(), _const(), deletion_core(), _div(), extract_model(), feasible(), _lin_ast() (+14 more)

### Community 5 - "val_modelmri.py"
Cohesion: 0.15
Nodes (20): scipy_stats, acf(), _clean(), diagnose(), _f(), ljung_box(), _peak(), ModelMRI adapter: diagnose why a model and a measured time series disagree.… (+12 more)

### Community 6 - "annotate.py"
Cohesion: 0.16
Nodes (16): concurrent_futures, functools, confidence(), fetch(), normalize(), _ols(), Annotation search against public REST APIs (EBI OLS4 for ChEBI/GO, UniProt…, Heuristic 0..1: exact label match > synonym match > prefix > search rank only. (+8 more)

### Community 7 - "mcp_server.py"
Cohesion: 0.11
Nodes (18): difflib, re, delete(), file_path(), files(), project_dir(), script.run: run user Python in a separate `python3 -I` process with te, rr,…, The folder for payload["project"]; ids are app-generated, but sanitise anyway… (+10 more)

### Community 8 - "val_bioproof.py"
Cohesion: 0.13
Nodes (18): fractions, _bioproof_cli(), _evaluate(), _frac(), _law_text(), _left_null_space(), _primitive(), BioProof adapter: exact verification of linear conservation laws. Engine: exact… (+10 more)

### Community 9 - "val_biobit.py"
Cohesion: 0.22
Nodes (12): itertools, _from_data(), _gauss_logdet(), _lagged(), BioBit (proposed Davidson tool): which measured species are redundant for…, Normalised RMSE on the test set (RMSE / std of y_test) of a ridge fit with…, Stack (features, target) rows from each trajectory: features = cols at t,…, Calibration-problem experiments -> per-experiment arrays on a uniform grid… (+4 more)

### Community 10 - "val_structure.py"
Cohesion: 0.35
Nodes (11): _f(), flux(), negativity(), Fast structural checks on the editor's model: stoichiometry, reachability,…, Floating species that are only consumed, only produced, or in no reaction., Species that start at 0 and no chain of firable reactions can produce., reachability(), run() (+3 more)

### Community 11 - "c_child"
Cohesion: 0.16
Nodes (20): sbml(), c_child(), batch(), bump(), load(), load1(), mat(), mca() (+12 more)

### Community 12 - "time"
Cohesion: 0.25
Nodes (10): chronocell_core, chronocell_core_sbml, chronocell_optimization_analysis, _clean(), _error(), ChronoCell adapter: is a composite of staggered measurements a state the model…, NaN/inf are not valid JSON for the browser., _report() (+2 more)

### Community 13 - "__init__.py"
Cohesion: 0.09
Nodes (18): importlib, pkgutil, Feature registry: every module in this package exports HANDLERS = {"area.verb":…, _missing_input(), Validation collector: lists every val_* tool and runs a chosen set. Tool…, Inputs a tool requires that the runAll caller did not give: reported as…, _report(), run_all() (+10 more)

### Community 14 - "AntimonyGrammarListener"
Cohesion: 0.05
Nodes (9): AntimonyGrammarListener, Event_assignment_listContext, Event_assignmentContext, Event_triggerContext, Import_Context, NamemaybeinContext, Unit_assignmentContext, Var_nameContext (+1 more)

### Community 15 - "Session"
Cohesion: 0.15
Nodes (11): Headless tools (fallback when the app is closed), _matrix(), _num(), UI names -> roadrunner selectors. Bare species = concentration; "S1'" =…, Gillespie SSA on a fixed grid. Replicate i uses seed + i on a fresh model (this…, NamedArray / ndarray -> {rows, columns, values} as WebIridium's…, One model per socket; rebuilt only when the Antimony text changes., resetAll keeps init(...) values set earlier, so a slider moved back to its… (+3 more)

### Community 16 - "os"
Cohesion: 0.09
Nodes (12): os, Launcher static server: base path, MIME types (.wasm/.mjs), SPA fallback, 404s.…, Ctx, python3 server/tests/test_validation.py — structural checks and the val.*…, tempfile, Ctx, Project script folder: save/list/read/delete, run writes files into the folder,…, Ctx (+4 more)

### Community 17 - "AppDelegate"
Cohesion: 0.06
Nodes (33): AppKit, Bool, Data, Error, Int32, Notification, NSApplication, NSApplicationDelegate (+25 more)

### Community 22 - "val_ratelaws.py"
Cohesion: 0.06
Nodes (72): glob, keyword, _add(), _align_cost(), annotations(), _applies(), behavioural_findings(), bind() (+64 more)

### Community 24 - "calibration.py"
Cohesion: 0.06
Nodes (40): ast, scipy, _arr(), _base_id(), Cancelled, _checked(), eval_expr(), ev() (+32 more)

### Community 25 - "ResultsTabbedPanel.tsx"
Cohesion: 0.16
Nodes (17): Plot3DPanel(), hwacha_src_app_results_results_module, Empty(), icon(), ResultTabbedPanel(), TablePanel(), ArrayTable, hwacha_src_components_tabbedpanel_module (+9 more)

### Community 27 - "Server"
Cohesion: 0.12
Nodes (10): app_tool_name(), bridge_call(), main(), obj(), One bridge.call over a fresh socket to the engine; progress frames go to…, calib.parseData' -> 'calib_parse_data'., Replace `id = value` assignments in Antimony; ids with no assignment are…, Server (+2 more)

### Community 28 - "sys"
Cohesion: 0.06
Nodes (44): asyncio, ctypes, json, math, numpy, pathlib, platform, queue (+36 more)

### Community 29 - "export.py"
Cohesion: 0.21
Nodes (15): metadata_parse(), _norm(), _object(), omex(), parse_metadata(), python(), Desktop-Iridium export parity: SBML, tellurium_nitro script, SED-ML L1V4,…, time_start and timestart are the same key (spec 3.2); applied to the top level… (+7 more)

### Community 30 - "project.tsx"
Cohesion: 0.05
Nodes (56): AppContent(), AppWithHooks(), getDefaultResultsPanelWidth(), hwacha_src_app_app_module, AppErrorWrapperPage, hwacha_src_app_apperrorwrapperpage_module, Props, State (+48 more)

### Community 31 - "test_calibration.py"
Cohesion: 0.18
Nodes (6): Cancel, Ctx, exp(), fit(), Calibration engine checks with a fake ctx. Run: python3…, synth()

### Community 32 - "test_export.py"
Cohesion: 0.10
Nodes (10): base64, io, libcombine, libsedml, Ctx, Checks calib.parseData / calib.suggestMapping with a fake ctx. Run: python3…, RR, Ctx (+2 more)

### Community 33 - "generatePlotParameters.ts"
Cohesion: 0.14
Nodes (28): FloatingLegend(), FloatingLegendProps, LegendDataItem, LegendItem(), hwacha_src_app_results_floatinglegend_module, Position, TODO: add some tests for this? (snapshot), TODO: add clamping (+20 more)

### Community 38 - "jotai"
Cohesion: 0.06
Nodes (55): EditorPanel(), hwacha_src_app_editorpanel_module, TODO: add unit tests for this, getLinearDistribution(), getLogarithmicDistribution(), ModelSemanticsChecker(), addVariablePresetToModel(), createLoadPresetCommandHandler() (+47 more)

### Community 39 - "settings.ts"
Cohesion: 0.16
Nodes (22): PlotPanel(), AxisRange, CheckField(), NumberField(), PlotQuickActionsPanel(), usePlottedRange(), ArrayTableProps, decimalPlacesAtom (+14 more)

### Community 40 - "ValidationWorkspace.tsx"
Cohesion: 0.15
Nodes (20): Finding, locate(), parseData(), Report, SD, ValData, ValTool, abortAtom (+12 more)

### Community 41 - "ParameterScanPanel.tsx"
Cohesion: 0.09
Nodes (41): INDEPENDENT_VARIABLE_CATEGORIES, IndependentVariableSelector(), hwacha_src_app_simulation_independentvariableselector_module, ParameterScanPanel(), ParameterScanPanelProps, TODO: fix having <=1 number of values causing an error, TODO: make sure your min can't be more than max (and add validators for the…, GroupBox() (+33 more)

### Community 43 - "hwacha/package.json"
Cohesion: 0.07
Nodes (34): name, private, type, version, workspaces, babel-plugin-react-compiler, eslint, eslint-config-prettier (+26 more)

### Community 44 - "useProjectActions"
Cohesion: 0.22
Nodes (14): getFirstSentence(), hwacha_src_app_start_searchitem_module, SearchItem(), SearchItemProps, hwacha_src_app_start_searchsection_module, SearchSection(), hwacha_src_components_input_searchbox_module, SearchBox() (+6 more)

### Community 45 - "PathwayWorkspace.tsx"
Cohesion: 0.14
Nodes (26): BoardProps, Gesture, hwacha_src_nitro_pathway_board_view, Annotation, autoLayout(), clamp(), DiffLine, eadesOrder() (+18 more)

### Community 46 - "AiChat.tsx"
Cohesion: 0.11
Nodes (27): getVerboseError(), AVAILABLE_MODELS, AiChat(), AiChatContext, consentedAtom, KeyEntry(), Markdown(), markdownComponents (+19 more)

### Community 47 - "AppMenubar.tsx"
Cohesion: 0.13
Nodes (29): AboutDialog(), AppMenubar(), ExportMenu(), EXPORTS, hwacha_src_app_appmenubar_module, RunMenu(), CloseProjectButton(), CloseProjectButtonProps (+21 more)

### Community 48 - "savedData.ts"
Cohesion: 0.12
Nodes (29): AxisSettings, GraphSettingsV1, GridSettings, GraphSettingsV2, migrateGraphSettingsV1V2(), AxisSettings, GridSettings, IridiumDataV1 (+21 more)

### Community 49 - "DataStep.tsx"
Cohesion: 0.14
Nodes (32): buildExperiment(), conditionKey(), countMissing(), excludeRowTransform(), formatOf(), isMissing(), isRowExcluded(), keptRows() (+24 more)

### Community 50 - "IconButton"
Cohesion: 0.17
Nodes (24): GraphSettingsControls(), DownloadPlot3DButton(), DownloadPlotButton(), DownloadSteadyState3DButton(), getIconTextFromName(), hwacha_src_app_start_projectitem_module, ProjectItem(), DropdownMenuContent() (+16 more)

### Community 51 - "SymbolTableVisitor.ts"
Cohesion: 0.13
Nodes (10): duplicateParameterError(), functionAlreadyExistsError(), incompatibleTypesError(), overriddenValueWarning(), overridingValueWarning(), predefConstantValueAssignmentError(), TODO: might make sense to initialize every var to a overarrching type?, TODO: might make sense to initialize every var to a overarrching type? (+2 more)

### Community 52 - "ModelContext"
Cohesion: 0.06
Nodes (3): FunctionContext, ModelContext, Modular_modelContext

### Community 53 - "devDependencies"
Cohesion: 0.06
Nodes (32): devDependencies, babel-plugin-react-compiler, eslint, eslint-config-prettier, @eslint/js, eslint-plugin-jest-dom, eslint-plugin-react, eslint-plugin-react-hooks (+24 more)

### Community 54 - "SlidersPanel.tsx"
Cohesion: 0.14
Nodes (23): NoActiveProjectPanel(), CopyToModelButton(), fmt(), rangeAround(), recentred(), DEFAULT_ON, hwacha_src_app_sliders_sliderspanel_module, SLIDER_CATEGORY_ORDER (+15 more)

### Community 55 - "ResultsStep.tsx"
Cohesion: 0.15
Nodes (25): getDefaultColorForIndex(), Chart(), AssignmentChange, assignmentDiff(), assignments(), csvCell(), fmt(), trajectoriesCsv() (+17 more)

### Community 56 - "OVERVIEW.md"
Cohesion: 0.07
Nodes (21): conventions, getting icons, using icons, migrations, what data goes in what, Adding new example models, code style, Non-React Layer (+13 more)

### Community 57 - "graphPresets.ts"
Cohesion: 0.12
Nodes (24): hwacha_src_app_graphsettings_graphsettingscontrols_module, addGraphPresetAtom, builtinGraphPresets, _builtinGraphPresetsAtom, currentPresetAtom, deleteGraphPresetAtom, getPreset(), GraphPresets (+16 more)

### Community 58 - "overlays.ts"
Cohesion: 0.24
Nodes (10): DatasetItemProps, SeriesLineChartProps, Dataset, getAvailableName(), getColumnsFromCsv(), importCsvDatasetAtom, ImportResult, MarkerSymbol (+2 more)

### Community 59 - "AtomContext"
Cohesion: 0.05
Nodes (4): AtomContext, PowerContext, ProductContext, SumContext

### Community 60 - "VariableGroup.tsx"
Cohesion: 0.12
Nodes (28): GenericVariableItem(), GenericVariableItemProps, DEFAULT_OPEN_GROUPS, TODO: add accessibility stuff like aria-controlled by, etc., VariableGroup(), VariableGroupProps, VariableItem, VariableItemProps (+20 more)

### Community 61 - "ScriptWorkspace.tsx"
Cohesion: 0.12
Nodes (23): editorContentAtom, FileEntry, FileList(), FilePreview, Props, size(), when(), appendCapped() (+15 more)

### Community 62 - "CopasiWorker.ts"
Cohesion: 0.17
Nodes (13): hwacha_src_vendor_antimony_wrap, hwacha_src_vendor_copasi, hwacha_src_vendor_copasijs, hwacha_src_vendor_libantimony, handleAction(), loadLibraries(), TODO: notify user about these warnings, TODO: notify user about these warnings (+5 more)

### Community 63 - "StartPanel.test.tsx"
Cohesion: 0.18
Nodes (19): getProjectDataWithName(), closeCurrentProjectRaw(), deleteProjectRaw(), listProjectsRaw(), newProjectRaw(), openProjectRaw(), saveProjectRaw(), getNewProjectData() (+11 more)

### Community 64 - "vitest"
Cohesion: 0.23
Nodes (12): App(), TODO: add more tests, renderExamples(), TODO: add more tests, calls, run(), Seed(), renderFlush() (+4 more)

### Community 65 - "ChatPanel.tsx"
Cohesion: 0.11
Nodes (22): ApiKeyEntryField(), ApiKeyEntryFieldProps, ChatPanelProps, ChatSettings(), hwacha_src_app_chatpanel_module, activeConversationAtom, ChatConversation, chatHistoryAtom (+14 more)

### Community 66 - "GraphSettingsPanel.tsx"
Cohesion: 0.09
Nodes (40): GlobalSettingsPanel(), simulatorOptions, themeOptions, hwacha_src_app_graphsettings_graphsettingspanel_module, PlotSettingsPanel(), PlotSettingsPanelProps, DatasetItem(), DatasetVariableItem() (+32 more)

### Community 67 - "AntimonyGrammarLexer"
Cohesion: 0.12
Nodes (5): AntimonyGrammarLexer, addParseErrors(), ErrorListener, getErrors(), removeCarriageReturn()

### Community 68 - "SrcRange"
Cohesion: 0.17
Nodes (5): ParamAndNameTable, SymbolTable, SrcPosition, SrcRange, Variable

### Community 69 - "taskPool.ts"
Cohesion: 0.11
Nodes (25): worker interface, createWorker(), TODO: mock this? or maybe not, Action, ErrorResult, TODO: Add automatically killing unused workers., Result, SocketInfo (+17 more)

### Community 70 - "features/db.ts"
Cohesion: 0.17
Nodes (20): DatabaseInitializer(), DatabaseInitializerProps, hwacha_src_app_databaseinitializer_module, checkMainDb(), deleteProjectRaw(), ensureMigrateDbFromOpfs(), listProjectsRaw(), newProjectRaw() (+12 more)

### Community 71 - "sharedPanelTests.tsx"
Cohesion: 0.20
Nodes (17): TODO: need tests to see if the plot display is correct, TODO: need test to see if simple setting updates are working correctly, ForceModelUpdateButton(), itShouldBeCancellable(), itShouldBeLoadingWhenModelIsLoading(), itShouldDisableWhenStartingSimulation(), itShouldDisplayPlot(), itShouldDisplayToasts() (+9 more)

### Community 73 - "ModelSemanticChecker.ts"
Cohesion: 0.13
Nodes (18): antimonyLanguage, parseErrors, TODO: probably change the grammar later, for now we remove carriage returns, defaultValueWarning(), modelAlreadyExistsError(), overridingDisplayNameWarning(), TODO: add overriden warning later, this would also, unitializedParameterError() (+10 more)

### Community 74 - "ErrorVisitor.ts"
Cohesion: 0.13
Nodes (7): ErrorVisitor, nameAndScope, TODO: take care of mmodels, TODO: fix this method!! wrong srcRange for assignements., scope, GlobalST, ErrorUnderline

### Community 75 - "Simulator.ts"
Cohesion: 0.07
Nodes (32): empty, Opt, result, CopasiSimulator, LibSbmlSimTimeCourseResult, LoadModelResponse, RoadrunnerServerSimulator, SteadyStateAction (+24 more)

### Community 76 - "RunStep.tsx"
Cohesion: 0.11
Nodes (28): base, k1, ConvergenceChart(), matchPreset(), METHODS, hwacha_src_nitro_calibration_runstep_module, MULTI, OBJECTIVES (+20 more)

### Community 77 - "Ctx"
Cohesion: 0.11
Nodes (13): loop(), Bridge, Ctx, _dumps(), main(), What a feature handler gets: the socket's model, progress reporting, and…, A private RoadRunner for long jobs, so sliders and plots keep working meanwhile., App bridge (docs/CONTRACTS.md): callers send bridge.call, the server pushes it… (+5 more)

### Community 78 - "Inspector.tsx"
Cohesion: 0.22
Nodes (15): Board(), segment(), DBS, Field(), Inspector(), InspectorProps, QUALIFIERS, SearchHit (+7 more)

### Community 79 - "compilerOptions"
Cohesion: 0.09
Nodes (21): compilerOptions, allowImportingTsExtensions, erasableSyntaxOnly, jsx, lib, module, moduleDetection, moduleResolution (+13 more)

### Community 80 - "dependencies"
Cohesion: 0.10
Nodes (21): dependencies, allotment, antlr4ts, chroma-js, clsx, echarts, echarts-gl, idb (+13 more)

### Community 81 - "AppStatusBar.tsx"
Cohesion: 0.06
Nodes (41): AppStatusBar(), ENGINE_LABEL, ENGINE_OFFLINE_TITLE, engineRetryAtom, EngineState, engineStateAtom, EngineStatusItem(), MissingDataStatusItem() (+33 more)

### Community 82 - "saving.ts"
Cohesion: 0.23
Nodes (13): useAutoSave(), useAutoSavePartial(), saveProjectRaw(), IridiumData, ResultsData, incrementDbChangeIdAtom, isSavingAtom, savedCodeAtom (+5 more)

### Community 84 - "CalibrationWorkspace.tsx"
Cohesion: 0.24
Nodes (8): CalibrationWorkspace(), hwacha_src_nitro_calibration_calibrationworkspace_module, STEPS, CalibStep, Workspace, ref_assets_icons_layersicon_svg_react, ref_assets_icons_pencilicon_svg_react, ref_assets_icons_pythonicon_svg_react

### Community 85 - "compilerOptions"
Cohesion: 0.11
Nodes (18): compilerOptions, allowImportingTsExtensions, erasableSyntaxOnly, lib, module, moduleDetection, moduleResolution, noEmit (+10 more)

### Community 88 - "test_ai.py"
Cohesion: 0.16
Nodes (10): stat, Ctx, ai.* checks with fake CLIs on PATH and a local fake SSE server. No real paid…, test_anthropic_sse_and_openai_local(), test_cancel(), test_claude_edit_becomes_proposal(), test_claude_error(), test_claude_stream() (+2 more)

### Community 89 - "Toolbar.tsx"
Cohesion: 0.11
Nodes (23): hwacha_src_app_sidebar_module, PANEL_ICONS, TODO: https://www.w3.org/WAI/ARIA/apg/patterns/tabs/, Sidebar(), SidebarItem(), SidebarItemProps, SidebarProps, TAB_ALIASES (+15 more)

### Community 90 - "WorkerPool"
Cohesion: 0.13
Nodes (11): antimonyWorkerPool, convertSbmlToAntimony(), fileWorker, LibSbmlSimSimulator, WorkerPool, createWorker(), WorkerType, ref_workers_antimonyworker_worker (+3 more)

### Community 91 - "biomodels.ts"
Cohesion: 0.23
Nodes (11): hwacha_src_assets_biomodelscache, doesModelMatchTerm(), getBiomodelContentUrl(), getSearchTypeFromSearchTerm(), GITHUB_HEADERS, loadBiomodelSbml(), loadCache(), TODO: unit test this (+3 more)

### Community 92 - "SteadyStateTablePanel.tsx"
Cohesion: 0.17
Nodes (17): DownloadTableButton(), columnsFromSteadyStateItem(), decimalPlacesAtom, TODO: make more accessible for screenreaders, Section(), SteadyStateResultPanel(), DataTable, DataTableProps (+9 more)

### Community 93 - "ProjectSection.tsx"
Cohesion: 0.18
Nodes (12): ConversationItem(), hwacha_src_app_start_projectsection_module, ProjectSection(), hwacha_src_app_start_startpanel_module, StartPanel(), biomodelsDateToEnglish(), errorToDisplayString(), MONTHS (+4 more)

### Community 94 - "components/Toast.tsx"
Cohesion: 0.20
Nodes (11): hwacha_src_components_toast_module, ToastAction, ToastContext, ToastDispatchContext, ToastProvider(), toastReducer(), ToastType, typeIcons (+3 more)

### Community 95 - "FileSystemWorker.ts"
Cohesion: 0.28
Nodes (11): ProjectId, UnknownProjectData, getAllProjects(), GetAllProjectsAction, GetAllProjectsResult, getJsonFileContents(), getProjectsDirHandle(), getRootHandle() (+3 more)

### Community 96 - "LibSbmlSimWorker.ts"
Cohesion: 0.24
Nodes (10): hwacha_src_vendor_libsbmlsim, hwacha_src_vendor_libsbmlsim_d, hwacha_src_vendor_libsbmlsim_d_simulator, handleAction(), loadLibraries(), mapToRecord(), TODO: make work with the start time, TODO: notify user about these warnings (+2 more)

### Community 97 - "Getting Started"
Cohesion: 0.15
Nodes (10): Finishing Up, Getting Started, Loading Examples, Making Your First Project, Next Steps, Running a Simulation, Using Sliders, Introduction (+2 more)

### Community 98 - "AppBridge.tsx"
Cohesion: 0.10
Nodes (32): AboutDialogProps, hwacha_src_app_aboutdialogue_module, getInitialSliderState(), arg, Args, BridgeError, BridgeReply, capRows() (+24 more)

### Community 99 - "scripts"
Cohesion: 0.17
Nodes (12): scripts, bench, build, coverage, dev, format, format:check, lint (+4 more)

### Community 100 - ".call"
Cohesion: 0.31
Nodes (5): log(), Exception, RpcError, progress(), _json_default()

### Community 103 - "e2e_mcp_app.py"
Cohesion: 0.24
Nodes (7): call(), noisy_csv(), End to end against the OPEN Hwacha app: MCP server over stdio -> engine (47137)…, -> (isError, structured result or text)., A->B->C analytic solution at TRUTH, 5% multiplicative noise, sd column = 5% of…, rpc(), step()

### Community 104 - "Calibration engine (`server/features/calibration.py`)"
Cohesion: 0.22
Nodes (9): `calib.script`, Calibration engine (`server/features/calibration.py`), Methods, Not done, Objectives, Parameters, Progress and cancel, Simulation (+1 more)

### Community 105 - "Features"
Cohesion: 0.13
Nodes (14): Calibration (`calib.*`, module `server/features/calibration*.py`), MCP (`server/mcp_server.py`), Message contracts, Scripts (`script.*`, module `server/features/scripts.py`), Validation (`val.*`, modules `server/features/val_<tool>.py`, collector `server/features/validation.py`), AI assistant (inside the app), Calibrate (fit the model to lab data), Export (+6 more)

### Community 106 - "SteadyState3DPanel.tsx"
Cohesion: 0.13
Nodes (25): AXES, fmt(), generateSteadyState3DParameters(), SIGN_SCHEME, STEADY_STATE_3D_TITLES, steadyState3DMatrix(), ITEMS, SCHEME_OPTIONS (+17 more)

### Community 107 - "ExamplesPanel.tsx"
Cohesion: 0.14
Nodes (18): ExampleButton(), ExamplesPanelProps, hwacha_src_app_examplespanel_module, TODO: unit test, useRunExample(), hwacha_src_components_pulseloader_module, PulseLoader, PulseLoaderProps (+10 more)

### Community 108 - "clsx"
Cohesion: 0.14
Nodes (16): DialogProps, hwacha_src_components_dialog_module, hwacha_src_components_input_numberbox_module, NumberBox(), NumberBoxProps, hwacha_src_components_input_select_module, Select(), SelectItem() (+8 more)

### Community 109 - "mockToast.tsx"
Cohesion: 0.33
Nodes (7): ToastContext, ToastProvider(), useToast(), ToastInfo, addMockToast(), resetToastHistory(), toastHistory

### Community 111 - "results/v1.ts"
Cohesion: 0.18
Nodes (10): HistoryRecord, ParameterScanExtras, ParameterScanResult, ResultsDataV1, SimulationResult, SteadyStateParameterScanResult, SteadyStateResult, SteadyStateResultItem (+2 more)

### Community 113 - "antimony-language/package.json"
Cohesion: 0.20
Nodes (9): description, devDependencies, antlr4ts-cli, name, scripts, antlr4ts, type, version (+1 more)

### Community 114 - "simulators.bench.ts"
Cohesion: 0.28
Nodes (6): simulatorModels, simulators, testModels, ref_firczuk_large_ant_raw, ref_kholodenko_medium_ant_raw, ref_smallbone_xlarge_ant_raw

### Community 116 - "vitestSetup.ts"
Cohesion: 0.20
Nodes (4): mockLocalStorage, MockMediaQueryList, MockPointerEvent, @testing-library/jest-dom

### Community 117 - "Hwacha"
Cohesion: 0.18
Nodes (11): A five-minute tour, Credits and licence, For developers, Hwacha, Install, Let an AI use Hwacha for you (MCP), Limits and safety, Set it up (+3 more)

### Community 124 - "vite.config.ts"
Cohesion: 0.25
Nodes (6): includeGoatCounterPlugin, ref_path, vite, vite-plugin-node-polyfills, vite-plugin-svgr, @vitejs/plugin-react

### Community 125 - "AntimonyGrammarParser.ts"
Cohesion: 0.05
Nodes (8): ApostropheContext, Bool_expContext, Decl_assignmentContext, Decl_itemContext, EmptyContext, In_compContext, Unit_declarationContext, antlr4ts

### Community 126 - "IconButton.tsx"
Cohesion: 0.29
Nodes (5): hwacha_src_app_noactiveprojectpanel_module, hwacha_src_components_button_module, IconButtonProps, hwacha_src_components_iconbutton_module, ref_assets_icons_plusicon_svg_react

### Community 132 - "AntimonyGrammarVisitor"
Cohesion: 0.06
Nodes (6): Is_assignmentContext, Mmodel_callContext, ParametersContext, SbotermContext, UnitContext, AntimonyGrammarVisitor

### Community 136 - "main.tsx"
Cohesion: 0.38
Nodes (4): installHoverNames(), name(), echarts-gl, react-dom

### Community 139 - "tsconfig.antlr.json"
Cohesion: 0.33
Nodes (5): compilerOptions, verbatimModuleSyntax, extends, include, ./tsconfig.app.json

### Community 140 - "launcher.py"
Cohesion: 0.18
Nodes (9): argparse, http_server, mimetypes, Handler, main(), make_http(), Hwacha launcher: one process serving the built UI and the engine.…, _watch_parent() (+1 more)

### Community 141 - "Benchmarks: RoadRunner Nitro vs libRoadRunner"
Cohesion: 0.40
Nodes (4): Benchmarks: RoadRunner Nitro vs libRoadRunner, C API (what Iridium calls), Summary, What did not go well (read this before quoting the numbers)

### Community 142 - "ProjectName.tsx"
Cohesion: 0.50
Nodes (4): hwacha_src_app_projectname_module, ProjectNameProps, ProjectItemProps, Metadata

### Community 143 - "how to modify change saved data"
Cohesion: 0.33
Nodes (6): 1. defining the migration, 2. updating the types, 3. integrating the migration, 4. ensure loads, tests, how to modify change saved data, UnknownIridiumData

### Community 144 - "WorkspaceProvider"
Cohesion: 0.40
Nodes (6): AppProvider(), Initialize(), UglyMountGraphPresets(), WorkspaceProvider(), TooltipProvider(), TestApp()

### Community 145 - "OpenAIModel.ts"
Cohesion: 0.50
Nodes (3): OpenAiMessage, OpenAiOutput, OpenAiResponse

### Community 148 - "echarts-gl.d.ts"
Cohesion: 0.50
Nodes (3): echarts-gl, echarts-gl/charts, echarts-gl/components

## Knowledge Gaps
- **451 isolated node(s):** `name`, `workspaces`, `private`, `version`, `type` (+446 more)
  These have ≤1 connection - possible missing edges or undocumented components. (Counts symbols only; 1103 node(s) total have ≤1 connection when file, concept and rationale nodes are included.)
- **45 thin communities (<3 nodes) omitted from report** — run `graphify query` to explore isolated nodes.

## Suggested Questions
_Questions this graph is uniquely positioned to answer:_

- **Why does `Hwacha MCP server` connect `Hwacha MCP server` to `Session`?**
  _High betweenness centrality (0.272) - this node is a cross-community bridge._
- **Why does `name()` connect `main.tsx` to `Hwacha MCP server`, `VariableGroup.tsx`?**
  _High betweenness centrality (0.268) - this node is a cross-community bridge._
- **Why does `App tools: drive the open Hwacha window` connect `Hwacha MCP server` to `main.tsx`?**
  _High betweenness centrality (0.268) - this node is a cross-community bridge._
- **What connects `name`, `workspaces`, `private` to the rest of the system?**
  _451 weakly-connected nodes found - possible documentation gaps or missing edges._
- **Should `pathway.py` be split into smaller, more focused modules?**
  _Cohesion score 0.08446455505279035 - nodes in this community are weakly interconnected._
- **Should `ai.py` be split into smaller, more focused modules?**
  _Cohesion score 0.1126984126984127 - nodes in this community are weakly interconnected._
- **Should `calibration_data.py` be split into smaller, more focused modules?**
  _Cohesion score 0.14461538461538462 - nodes in this community are weakly interconnected._