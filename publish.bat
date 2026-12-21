@echo off
chcp 936 >nul
setlocal
cd /d "%~dp0"

echo ==============================================
echo    MagicClean - 一键发布到 GitHub
echo ==============================================
echo.

rem ---- 检查 git 仓库 ----
git rev-parse --is-inside-work-tree >nul 2>nul
if errorlevel 1 (
    echo [错误] 当前目录不是 git 仓库
    pause
    exit /b 1
)

rem ---- 获取当前分支 ----
set "BRANCH="
for /f "tokens=*" %%b in ('git branch --show-current') do set "BRANCH=%%b"
if "%BRANCH%"=="" (
    echo [错误] 无法获取当前分支名
    pause
    exit /b 1
)
echo 当前分支: %BRANCH%

rem ---- 暂存全部改动（.gitignore 忽略的文件不会包含） ----
git add -A
if errorlevel 1 (
    echo [错误] git add 失败
    pause
    exit /b 1
)

rem ---- 有改动才提交，否则直接去推送 ----
git diff --cached --quiet
if errorlevel 1 goto :do_commit
echo [信息] 没有新改动，跳过提交步骤
goto :do_push

:do_commit
rem 提交信息：命令行参数优先，未提供则交互输入
set "MSG=%*"
if not "%MSG%"=="" goto :run_commit
set /p "MSG=请输入提交信息: "
if not "%MSG%"=="" goto :run_commit
echo [错误] 提交信息不能为空，已取消
pause
exit /b 1

:run_commit
git commit -m "%MSG%"
if errorlevel 1 (
    echo [错误] 提交失败，请检查上面的输出
    pause
    exit /b 1
)
echo [成功] 已提交: %MSG%

:do_push
echo.
echo 正在推送到 origin/%BRANCH% ...
git push -u origin %BRANCH%
if errorlevel 1 (
    echo.
    echo [错误] 推送失败！
    echo         如果远端有本地没有的提交，请先执行：
    echo             git pull --rebase origin %BRANCH%
    echo         然后重新运行本脚本
    pause
    exit /b 1
)

echo.
echo ==============================================
echo  [成功] 发布完成！最新提交：
echo ==============================================
git log --oneline -1
echo.
pause