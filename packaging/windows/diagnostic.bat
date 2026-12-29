@echo off
rem Moskito — diagnostic Windows : double-cliquez pour collecter les informations
rem de dépannage (journal d'evenements, GPU, tentative de lancement).
rem Aucune donnee n'est envoyee : le dossier reste local, a transmettre au support.
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0diagnostic.ps1"
pause
