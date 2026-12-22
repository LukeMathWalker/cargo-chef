use std::path::Path;

use crate::support::{CargoWorkspace, check};
use assert_fs::TempDir;
use assert_fs::prelude::*;
use chef::Skeleton;
use expect_test::expect;
use predicates::prelude::*;

mod core;
mod masking;
mod toolchain;
mod workspace;
