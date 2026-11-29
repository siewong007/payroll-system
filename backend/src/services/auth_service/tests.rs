use super::*;
use crate::core::permission::{ALL_ROLES, role_permissions};

#[test]
fn two_factor_required_roles_cover_every_role_with_sensitive_permissions() {
    for &role in ALL_ROLES {
        let has_sensitive_perm = role_permissions(role)
            .iter()
            .any(|p| TWO_FACTOR_REQUIRED_GROUP_PERMS.contains(&p.as_str()));
        if has_sensitive_perm {
            assert!(
                TWO_FACTOR_REQUIRED_ROLES.contains(&role),
                "role {role} holds sensitive permissions and must be in TWO_FACTOR_REQUIRED_ROLES"
            );
        }
    }
    assert!(TWO_FACTOR_REQUIRED_ROLES.contains(&"hr_manager"));
    assert!(TWO_FACTOR_REQUIRED_ROLES.contains(&"exec"));
    assert!(!TWO_FACTOR_REQUIRED_ROLES.contains(&"employee"));
}
