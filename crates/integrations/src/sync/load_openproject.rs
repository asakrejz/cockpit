//! Loading tickets from OpenProject, for the sync.

use cockpit_core::{Loaded, Workspace};
use cockpit_i18n::msg;

use crate::Error;
use crate::openproject::{
    Lookups, MAX_WORK_PACKAGES, OpenProjectClient, comments_to_core, work_package_to_item,
};

/// Loads the open work packages of `projects` (identifiers), or of every project the key can
/// see when the list is empty. A list the instance does not give (statuses, versions) is a hint
/// and the tickets carry less; a project that cannot be read is a hint and the others still
/// load. `known` is the state of the workspace: the comments of a work package that has not
/// changed since are kept instead of asked for again.
pub async fn openproject_load(
    client: &OpenProjectClient,
    projects: &[String],
    known: &Workspace,
    now_ms: u64,
) -> Result<Loaded, Error> {
    let me = client.me().await?;
    let mut out = Loaded::default();
    let statuses = optional(&mut out, client.statuses().await)?;
    let versions = optional(&mut out, client.versions().await)?;
    let all_projects = optional(&mut out, client.projects().await)?;

    let mut packages = Vec::new();
    let mut truncated = false;
    let scopes: Vec<Option<&str>> = if projects.is_empty() {
        vec![None]
    } else {
        projects.iter().map(|p| Some(p.as_str())).collect()
    };
    for scope in scopes {
        match client.work_packages(scope).await {
            Ok(page) => {
                truncated |= page.truncated;
                packages.extend(page.items);
            }
            Err(Error::NotFound | Error::NoPermission) if scope.is_some() => {
                out.warn(msg!(
                    IntegrationsSyncProjectNotFound,
                    project = scope.unwrap_or_default()
                ));
            }
            Err(e) => return Err(e),
        }
    }
    // The same work package can come from a project and its sub-project.
    packages.sort_by_key(|wp| std::cmp::Reverse(wp.updated_at.clone()));
    let mut seen = std::collections::HashSet::new();
    packages.retain(|wp| seen.insert(wp.id));
    if packages.len() > MAX_WORK_PACKAGES {
        packages.truncate(MAX_WORK_PACKAGES);
        truncated = true;
    }
    if truncated {
        out.warn(msg!(
            IntegrationsSyncOpenprojectTruncated,
            n = MAX_WORK_PACKAGES
        ));
    }

    let look = Lookups {
        me: me.id,
        statuses: &statuses,
        projects: &all_projects,
        versions: &versions,
        today_s: (now_ms / 1000) as i64 / 86_400 * 86_400,
        site: client.site(),
    };
    for wp in packages {
        let mut item = work_package_to_item(&wp, &look);
        if let Some(project) = item.project()
            && let Some(name) = item.source_status_from_details()
            && let Some(status) = client.status_overrides(project).of(name)
        {
            item.status = status;
        }
        // Same change time as before: the comments of the last sync are still right.
        let unchanged = known
            .item(&item.id)
            .filter(|old| old.updated_ms.is_some() && old.updated_ms == item.updated_ms);
        match unchanged {
            Some(old) => item.comments = old.comments.clone(),
            None => match client.activities(wp.id).await {
                Ok(list) => item.comments = comments_to_core(&list, me.id),
                Err(Error::NotFound) => continue,
                Err(e) => return Err(e),
            },
        }
        out.items.push(item);
    }
    Ok(out)
}

/// A list the tickets can do without: a failure becomes a hint, except the ones that stop the
/// whole source (a rejected key, a rate limit).
fn optional<T>(out: &mut Loaded, list: Result<Vec<T>, Error>) -> Result<Vec<T>, Error> {
    match list {
        Ok(list) => Ok(list),
        Err(e @ (Error::RateLimit { .. } | Error::NotSignedIn)) => Err(e),
        Err(e) => {
            out.warn(msg!(IntegrationsSyncOpenprojectListFailed, error = e.msg()));
            Ok(Vec::new())
        }
    }
}
