@echo off
rem One-button launcher for the Information Welfare System (Windows).
rem Runs IWS_System\system_start\start.py with the system Python and pauses on failure.
setlocal
set "SCRIPT=%~dp0start.py"
set "PY=python"
python -c "import sys" >nul 2>nul || set "PY=py -3"
%PY% "%SCRIPT%" %*
set "CODE=%errorlevel%"
if not "%CODE%"=="0" (
  echo.
  echo IWS start failed ^(exit code %CODE%^).
  pause
)
endlocal & exit /b %CODE%
