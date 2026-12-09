// Copyright 2022 The AccessKit Authors. All rights reserved.
// Licensed under the Apache License, Version 2.0 (found in
// the LICENSE-APACHE file) or the MIT license (found in
// the LICENSE-MIT file), at your option.
//
// Modified for nexaccess in 2026 (port to zbus 6; forked from accesskit_atspi_common 0.21.2). See NOTICE.md.

use serde::{Deserialize, Serialize};
use zbus::Type;

#[derive(Deserialize, Serialize, Type)]
pub struct Action {
    pub localized_name: String,
    pub description: String,
    pub key_binding: String,
}
