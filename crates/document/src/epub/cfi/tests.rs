use super::{CfiPath, CfiRange, EpubCfi, IdAssertion, LocalPath, Offset, Step, TextAssertion};

fn step(index: u32, id: Option<&str>) -> Step {
    Step {
        index,
        id_assertion: id.map(|id| IdAssertion { id: id.to_owned() }),
    }
}

#[test]
fn formats_point_cfis() {
    let cfi = EpubCfi::Point(CfiPath {
        package_steps: vec![step(6, None), step(4, Some("chap01ref"))],
        content_steps: vec![
            step(4, Some("body01")),
            step(10, Some("para05")),
            step(2, None),
            step(1, None),
        ],
        offset: Some(Offset::Character {
            utf16_offset: 3,
            text_assertion: Some(TextAssertion {
                before: Some("yyy".to_owned()),
                after: None,
            }),
        }),
    });

    assert_eq!(
        cfi.to_string(),
        "epubcfi(/6/4[chap01ref]!/4[body01]/10[para05]/2/1:3[yyy])"
    );
}

#[test]
fn formats_range_cfis() {
    let cfi = EpubCfi::Range(CfiRange {
        parent: CfiPath {
            package_steps: vec![step(6, None), step(4, Some("chap01ref"))],
            content_steps: vec![step(4, Some("body01")), step(10, Some("para05"))],
            offset: None,
        },
        start: LocalPath {
            steps: vec![step(2, None), step(1, None)],
            offset: Some(Offset::Character {
                utf16_offset: 1,
                text_assertion: None,
            }),
        },
        end: LocalPath {
            steps: vec![step(3, None)],
            offset: Some(Offset::Character {
                utf16_offset: 4,
                text_assertion: None,
            }),
        },
    });

    assert_eq!(
        cfi.to_string(),
        "epubcfi(/6/4[chap01ref]!/4[body01]/10[para05],/2/1:1,/3:4)"
    );
}

#[test]
fn formats_text_assertion_forms_and_escapes() {
    let with_text = |before: Option<&str>, after: Option<&str>| {
        EpubCfi::Point(CfiPath {
            package_steps: vec![step(6, None)],
            content_steps: vec![step(1, None)],
            offset: Some(Offset::Character {
                utf16_offset: 0,
                text_assertion: Some(TextAssertion {
                    before: before.map(str::to_owned),
                    after: after.map(str::to_owned),
                }),
            }),
        })
        .to_string()
    };

    assert_eq!(
        with_text(Some("before"), Some("after")),
        "epubcfi(/6!/1:0[before,after])"
    );
    assert_eq!(with_text(Some("before"), None), "epubcfi(/6!/1:0[before])");
    assert_eq!(with_text(None, Some("after")), "epubcfi(/6!/1:0[,after])");
    assert_eq!(with_text(None, None), "epubcfi(/6!/1:0)");

    let cfi = EpubCfi::Point(CfiPath {
        package_steps: vec![step(6, Some("a^b[c](d),e;f=g"))],
        content_steps: vec![step(1, None)],
        offset: Some(Offset::Character {
            utf16_offset: 0,
            text_assertion: Some(TextAssertion {
                before: Some("x,y^z".to_owned()),
                after: Some("p[q];r=s".to_owned()),
            }),
        }),
    });
    assert_eq!(
        cfi.to_string(),
        "epubcfi(/6[a^^b^[c^]^(d^)^,e^;f^=g]!/1:0[x^,y^^z,p^[q^]^;r^=s])"
    );
}
