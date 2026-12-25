@echo off
if not defined NAB_DETECTORS set NAB_DETECTORS=e5raid,superannotate,fakespot,desklib
"%~dp0.venv\Scripts\python.exe" "%~dp0holdout.py" --model "%NAB_DETECTORS%" --stdin
