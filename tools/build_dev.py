"""Builds the commit checked out here with the project's own prebuilt engine for it, and prints the program's path."""
import argparse, sys
sys.path.insert(0, '.')
from tools.elaris_cli import dev_engine, project
runtime = dev_engine.resolve(); assert runtime, 'no prebuilt engine for this commit'
project.sync_workspace_lockfile()
project.build(argparse.Namespace(ui=False, rust=False, ladybird=False, release=False, jobs='4'), runtime=runtime, reuse_local=False)
project._configure_bridge_environment(dev_engine.library(runtime))
print('APP', dev_engine.stage_app(runtime, project._executable('debug')))
