//! Thin typed client for the Google People API v1 -- only the calls and
//! fields the contacts import reads: the account's own contacts
//! (`people/me/connections`), its labels (`contactGroups`), and their
//! photos.

use av_http::Method;
use av_utils::cancel::Cancel;
use av_utils::error::{Error, Result};
use serde::Deserialize;

use crate::client::{Client, Page, reason};

// ----------------------------------------------------------------------------
const BASE: &str = "https://people.googleapis.com/v1";

/// What a person is read with: everything a contact of the vault can hold.
const PERSON_FIELDS: &str = "names,nicknames,emailAddresses,phoneNumbers,addresses,\
                             birthdays,organizations,biographies,memberships,photos";

/// Where Google serves its photos, the host's end.
const PHOTO_HOST: &str = ".googleusercontent.com";

// ----------------------------------------------------------------------------
/// A contact of the account.
#[derive(Debug, Default, Clone, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Person {
    /// Google's id of the contact, `people/c…`.
    pub resource_name: String,
    pub etag: String,
    pub names: Vec<Name>,
    pub nicknames: Vec<Text>,
    pub email_addresses: Vec<Typed>,
    pub phone_numbers: Vec<Typed>,
    pub addresses: Vec<Address>,
    pub birthdays: Vec<Birthday>,
    pub organizations: Vec<Organization>,
    pub biographies: Vec<Biography>,
    pub memberships: Vec<Membership>,
    pub photos: Vec<Photo>,
}

// ----------------------------------------------------------------------------
#[derive(Debug, Default, Clone, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Name {
    pub display_name: String,
    pub given_name: String,
    pub family_name: String,
}

// ----------------------------------------------------------------------------
#[derive(Debug, Default, Clone, Deserialize, PartialEq)]
#[serde(default)]
pub struct Text {
    pub value: String,
}

// ----------------------------------------------------------------------------
/// An email or a phone number: its value, Google's type (`home`, `work`,
/// `mobile`, `other`, or the user's own label) and that type in the
/// account's language.
#[derive(Debug, Default, Clone, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Typed {
    pub value: String,
    /// A phone number in E.164 (`+1555…`), where Google could read it.
    pub canonical_form: String,
    #[serde(rename = "type")]
    pub kind: String,
    pub formatted_type: String,
}

// ----------------------------------------------------------------------------
#[derive(Debug, Default, Clone, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Address {
    /// The whole address as Google shows it, its lines apart.
    pub formatted_value: String,
    #[serde(rename = "type")]
    pub kind: String,
    pub formatted_type: String,
    pub street_address: String,
    pub extended_address: String,
    pub postal_code: String,
    pub city: String,
    pub region: String,
    pub country: String,
}

// ----------------------------------------------------------------------------
#[derive(Debug, Default, Clone, Deserialize, PartialEq)]
#[serde(default)]
pub struct Birthday {
    pub date: Option<Date>,
}

// ----------------------------------------------------------------------------
/// A day; `year` is 0 (or absent) for a birthday without one.
#[derive(Debug, Default, Clone, Copy, Deserialize, PartialEq)]
#[serde(default)]
pub struct Date {
    pub year: i32,
    pub month: i32,
    pub day: i32,
}

// ----------------------------------------------------------------------------
#[derive(Debug, Default, Clone, Deserialize, PartialEq)]
#[serde(default)]
pub struct Organization {
    pub name: String,
    /// The person's job title there.
    pub title: String,
}

// ----------------------------------------------------------------------------
#[derive(Debug, Default, Clone, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Biography {
    pub value: String,
    /// `TEXT_PLAIN` or `TEXT_HTML`.
    pub content_type: String,
}

// ----------------------------------------------------------------------------
#[derive(Debug, Default, Clone, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Membership {
    pub contact_group_membership: Option<GroupMembership>,
}

// ----------------------------------------------------------------------------
#[derive(Debug, Default, Clone, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct GroupMembership {
    pub contact_group_resource_name: String,
}

// ----------------------------------------------------------------------------
/// A photo of the person; `default` is the letter Google draws for one
/// without.
#[derive(Debug, Default, Clone, Deserialize, PartialEq)]
#[serde(default)]
pub struct Photo {
    pub url: String,
    pub default: bool,
    pub metadata: FieldMetadata,
}

// ----------------------------------------------------------------------------
#[derive(Debug, Default, Clone, Deserialize, PartialEq)]
#[serde(default)]
pub struct FieldMetadata {
    pub primary: bool,
}

impl Person {
    // ------------------------------------------------------------------------
    /// The URL of the person's own photo, the primary one if it has
    /// several; none for the letter Google draws.
    pub fn photo(&self) -> Option<&str> {
        let own = || {
            self.photos
                .iter()
                .filter(|p| !p.default && !p.url.is_empty())
        };
        let photo = own()
            .find(|p| p.metadata.primary)
            .or_else(|| own().next())?;
        Some(&photo.url)
    }

    // ------------------------------------------------------------------------
    /// The labels (contact groups) the person is in, by resource name.
    pub fn groups(&self) -> impl Iterator<Item = &str> {
        self.memberships
            .iter()
            .filter_map(|m| m.contact_group_membership.as_ref())
            .map(|g| g.contact_group_resource_name.as_str())
    }
}

// ----------------------------------------------------------------------------
/// A label of the account's contacts.
#[derive(Debug, Default, Clone, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct ContactGroup {
    pub resource_name: String,
    pub name: String,
    /// `USER_CONTACT_GROUP` for the user's own labels; Google's own
    /// (`myContacts`, `starred`, …) are `SYSTEM_CONTACT_GROUP`.
    pub group_type: String,
}

// ----------------------------------------------------------------------------
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Connections {
    #[serde(default)]
    connections: Vec<Person>,
    next_page_token: Option<String>,
}

impl Page for Connections {
    type Item = Person;
    // ------------------------------------------------------------------------
    fn into_parts(self) -> (Vec<Self::Item>, Option<String>, Option<String>) {
        (self.connections, self.next_page_token, None)
    }
}

// ----------------------------------------------------------------------------
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ContactGroups {
    #[serde(default)]
    contact_groups: Vec<ContactGroup>,
    next_page_token: Option<String>,
}

impl Page for ContactGroups {
    type Item = ContactGroup;
    // ------------------------------------------------------------------------
    fn into_parts(self) -> (Vec<Self::Item>, Option<String>, Option<String>) {
        (self.contact_groups, self.next_page_token, None)
    }
}

// ----------------------------------------------------------------------------
/// All contacts of the account (not Gmail's "Other contacts", which need a
/// scope of their own).
pub fn list_people(client: &Client, cancel: &Cancel) -> Result<Vec<Person>> {
    let url = format!("{BASE}/people/me/connections");
    let query = [("personFields", PERSON_FIELDS), ("pageSize", "1000")];
    Ok(client.list_all::<Connections>(cancel, &url, &query)?.items)
}

// ----------------------------------------------------------------------------
/// The user's own labels; Google's system groups are left out.
pub fn list_groups(client: &Client, cancel: &Cancel) -> Result<Vec<ContactGroup>> {
    let url = format!("{BASE}/contactGroups");
    let listed = client.list_all::<ContactGroups>(cancel, &url, &[("pageSize", "1000")])?;
    let mut groups = listed.items;
    groups.retain(|g| g.group_type == "USER_CONTACT_GROUP");
    Ok(groups)
}

// ----------------------------------------------------------------------------
/// The photo at `url`, one of [`Person::photo`]'s, `size` pixels a side
/// where Google has it so large. Only a URL of Google's photos is fetched,
/// and without the account's token: they are served to anyone who has the
/// URL.
pub fn photo(url: &str, size: u32, cancel: &Cancel) -> Result<Vec<u8>> {
    if !is_photo_url(url) {
        return Err(Error::InvalidArgument { arg: "url".into() });
    }
    av_http::Client::shared()
        .request(Method::Get, url)
        .query(&[("sz", &size.to_string())])
        .cancel_with(cancel)
        .send_logged(reason)?
        .bytes()
}

// ----------------------------------------------------------------------------
/// Whether `url` is one of Google's photos: `https://` on its photo host.
fn is_photo_url(url: &str) -> bool {
    let Some(rest) = url.strip_prefix("https://") else {
        return false;
    };
    let host = rest.split(['/', '?', '#']).next().unwrap_or_default();
    host.ends_with(PHOTO_HOST) && !host.contains(['@', ':'])
}

// ----------------------------------------------------------------------------
#[cfg(test)]
mod tests {
    use super::*;

    // ------------------------------------------------------------------------
    #[test]
    fn a_page_of_connections_reads_what_the_import_uses() {
        let page: Connections = serde_json::from_str(
            r#"{
              "connections": [{
                "resourceName": "people/c1",
                "etag": "%EgY",
                "names": [{"displayName": "Ingrid Brenner", "givenName": "Ingrid"}],
                "nicknames": [{"value": "Oma"}],
                "emailAddresses": [{"value": "ingrid@example.net", "type": "home",
                                    "formattedType": "Home"}],
                "phoneNumbers": [{"value": "040 5550129", "canonicalForm": "+49405550129",
                                  "type": "mobile", "formattedType": "Mobile"}],
                "addresses": [{"formattedValue": "Elbchaussee 1\n22763 Hamburg",
                               "type": "home"}],
                "birthdays": [{"date": {"month": 2, "day": 29}}],
                "organizations": [{"name": "Cogsworth", "title": "Owner"}],
                "biographies": [{"value": "Lisa's grandmother", "contentType": "TEXT_PLAIN"}],
                "memberships": [
                  {"contactGroupMembership": {"contactGroupResourceName": "contactGroups/fam"}},
                  {"domainMembership": {"inViewerDomain": false}}
                ],
                "photos": [
                  {"url": "https://lh3.googleusercontent.com/a", "default": true},
                  {"url": "https://lh3.googleusercontent.com/b"},
                  {"url": "https://lh3.googleusercontent.com/c", "metadata": {"primary": true}}
                ]
              }, {
                "resourceName": "people/c2",
                "etag": "%EgZ"
              }],
              "nextPageToken": "t2",
              "totalPeople": 2
            }"#,
        )
        .unwrap();
        let (people, next, _) = page.into_parts();
        assert_eq!(next.as_deref(), Some("t2"));
        let ingrid = &people[0];
        assert_eq!(ingrid.names[0].display_name, "Ingrid Brenner");
        assert_eq!(ingrid.phone_numbers[0].canonical_form, "+49405550129");
        assert_eq!(ingrid.phone_numbers[0].kind, "mobile");
        assert_eq!(ingrid.birthdays[0].date.unwrap().year, 0, "no year");
        assert_eq!(ingrid.groups().collect::<Vec<_>>(), ["contactGroups/fam"]);
        assert_eq!(ingrid.photo(), Some("https://lh3.googleusercontent.com/c"));
        assert_eq!(people[1].photo(), None);
        assert_eq!(
            people[1],
            Person {
                resource_name: "people/c2".into(),
                etag: "%EgZ".into(),
                ..Person::default()
            }
        );
    }

    // ------------------------------------------------------------------------
    #[test]
    fn only_googles_photos_are_fetched() {
        assert!(is_photo_url("https://lh3.googleusercontent.com/cm/AB=s100"));
        for url in [
            "http://lh3.googleusercontent.com/a",
            "https://example.com/googleusercontent.com/a",
            "https://lh3.googleusercontent.com.example.com/a",
            "https://user@lh3.googleusercontent.com/a",
            "https://googleusercontent.com/a",
        ] {
            assert!(!is_photo_url(url), "{url}");
        }
    }

    // ------------------------------------------------------------------------
    #[test]
    fn a_page_of_groups_reads_their_names_and_kinds() {
        let page: ContactGroups = serde_json::from_str(
            r#"{"contactGroups": [
                 {"resourceName": "contactGroups/fam", "name": "Family",
                  "groupType": "USER_CONTACT_GROUP", "memberCount": 6},
                 {"resourceName": "contactGroups/myContacts", "name": "myContacts",
                  "groupType": "SYSTEM_CONTACT_GROUP"}
               ]}"#,
        )
        .unwrap();
        let (groups, next, _) = page.into_parts();
        assert_eq!(next, None);
        assert_eq!(groups[0].name, "Family");
        assert_eq!(groups[1].group_type, "SYSTEM_CONTACT_GROUP");
    }
}
