members-title = 멤버
members-empty = 함께 듣는 사람을 보려면 세션을 시작하거나 참여하세요.

# login
login-restoring = 저장된 세션 확인 중…
login-authorizing = 브라우저에서 인증을 기다리는 중…
login-failed-title = 로그인 실패
login-problem-network = Maple가 음악 서비스에 연결할 수 없습니다. 인터넷 연결을 확인하고 다시 시도하세요.
login-problem-blocked = 음악 서비스가 현재 네트워크의 연결을 거부하고 있습니다. VPN을 사용 중이라면 다른 서버로 바꾸거나 VPN을 끄세요.
login-problem-cancelled = 브라우저에서 로그인이 승인되지 않았거나 시간이 초과되었습니다. 완료하려면 처음부터 다시 시작하세요.
login-sign-in = { $provider }(으)로 로그인
login-connect-cookies = 쿠키 수동 붙여넣기
login-cookie-open = { $provider } 열기
login-cookie-submit = 계속
login-cookie-hint = 여기에 Cookie 요청 헤더를 붙여넣으세요.
login-cookie-step-1 = music.youtube.com을 열고 로그인되어 있는지 확인하세요. 시크릿 창을 사용하는 것이 가장 좋습니다.
login-cookie-step-2 = F12 키를 누르고 네트워크(Network) 탭을 연 다음 페이지를 새로고침하세요.
login-cookie-step-3 = 이름이 "browse" 또는 "next"인 요청을 선택하세요.
login-cookie-step-4 = 헤더(Headers)에서 요청 헤더(Request Headers) 아래의 Cookie를 찾아 마우스 오른쪽 버튼으로 클릭하고 값을 복사하세요.
login-cookie-step-note = SAPISID 및 __Secure-3PAPISID를 포함한 전체 값을 붙여넣어야 합니다.
login-cookie-header-title = 로그인을 완료하려면 { $provider } 쿠키를 붙여넣으세요.
login-guest-title = 게스트 모드
login-guest-use = 게스트 모드 사용
login-usage-consent = Maple 사용자 수를 추정하는 데 도움을 주세요.
login-device-code = { $url }에서 이 코드를 입력하세요.
login-account-title = 계정 선택
login-account-detail = 이 세션에 두 개 이상의 Google 계정이 로그인되어 있습니다. Maple에서 사용할 계정을 선택하세요.
login-profile-title = 프로필 선택
login-profile-detail = 이 계정에 두 개 이상의 프로필이 있습니다. Maple에서 사용할 프로필을 선택하세요.
login-or = 또는
login-choose-title = { $provider }에 로그인
login-choose-detail = { $provider }에 로그인할 방법을 선택하세요.
login-step-label = { $total }단계 중 { $step }단계
login-step-sign-in-title = { $provider }에 로그인
login-step-sign-in-detail = 다음 단계: 컴퓨터에 있는 음악을 추가하면 준비가 끝납니다.
login-step-folders-title = 이 컴퓨터의 음악
login-step-folders-detail = Maple에서 { $provider }와(과) 함께 재생합니다.
login-step-done-title = 로그인되었습니다
login-step-done-detail = 모든 준비가 끝났습니다.
login-skip = 건너뛰기
login-continue = 계속
login-use-another = 다른 계정 사용
login-premium = Premium
login-free = 무료
login-tagline = 데스크톱에서 편안하게 즐기는 YouTube Music.
login-perks = Premium으로 누릴 수 있는 혜택
login-perk-quality = 더 높은 음질(256kbps)
login-perk-ads = 광고 없음, 백그라운드 재생
login-perk-downloads = 오프라인 감상을 위한 다운로드

# album and playlist pages

# artist page
artist-eyebrow = 아티스트
artist-monthly-listeners = { $count ->
    [one] 월별 리스너 { $value }명
   *[other] 월별 리스너 { $value }명
}
artist-popular = 인기 곡
artist-subscribe = 구독
artist-subscribed = 구독 중
artist-unsubscribe = 구독 취소
artist-subscribe-count = 구독 · { $value }
artist-subscribed-count = 구독 중 · { $value }
artist-popular-eyebrow = 이 아티스트 둘러보기
artist-popular-empty = 이 아티스트의 재생 가능한 곡이 아직 없습니다.
artist-favorite-songs = 즐겨찾기한 곡
artist-favorite-songs-count = { $count ->
    [one] 즐겨찾기에 있는 { $count }곡
   *[other] 즐겨찾기에 있는 { $count }곡
}
artist-releases = 발매작
artist-filter-all = 전체
artist-filter-singles = 싱글
artist-filter-eps = EP
artist-appears-on = 참여 앨범
album-also-like = 추천 앨범
album-tab-artists = 아티스트
album-label = ℗ { $label }

# user profile page
user-eyebrow = 프로필
user-followers = { $count ->
    [one] 팔로워 { $value }명
   *[other] 팔로워 { $value }명
}
user-following = { $count ->
   *[other] 팔로잉 { $value }명
}
user-playlists = 공개 플레이리스트
user-playlists-empty = 공개 플레이리스트가 아직 없습니다.

# home page
home-quick-picks = 빠른 선곡
home-quick-picks-empty = 몇 곡에 좋아요를 누르면 여기에 표시됩니다.
home-greeting = { $part ->
    [morning] 좋은 아침입니다
    [afternoon] 좋은 오후입니다
   *[evening] 좋은 저녁입니다
}
home-greeting-named = { $part ->
    [morning] { $name } 님, 좋은 아침입니다
    [afternoon] { $name } 님, 좋은 오후입니다
   *[evening] { $name } 님, 좋은 저녁입니다
}
home-filters = 홈 필터
home-filter-all = 전체
home-filter-local = 로컬 파일
home-shortcuts = 바로가기
home-recently-added = 최근 추가됨
home-favorite-albums = 즐겨찾기한 앨범
home-artists = 아티스트
home-collection-albums = 내 컬렉션의 앨범

# powerbar (quick search)
powerbar-title = 빠른 검색
powerbar-open = 열기
powerbar-song = 곡으로 이동
powerbar-start = 곡, 앨범, 아티스트, 플레이리스트 검색
powerbar-start-detail = 검색하고 연 항목이 다음에 여기에 표시됩니다.
search-field-hint = 곡, 앨범, 아티스트 검색
search-top-results = 상위 검색결과

# search page
search-placeholder = 어떤 음악을 듣고 싶으신가요?
search-browse = 모두 둘러보기
search-submit = 검색
search-open-link = Maple에서 링크 열기
search-recent = 최근 검색어
search-forget = 기록에서 제거
genre-empty = 여기에 표시할 항목이 아직 없습니다.
search-best-match = 상위 결과
search-no-matches = 일치하는 항목 없음
search-results = 결과
search-artists = 아티스트
search-albums-playlists = 앨범 및 플레이리스트
search-songs-videos = 곡 및 동영상
search-scopes = 곡 또는 동영상 표시
search-scope-all = 전체
search-scope-videos = 동영상
search-tag = { $kind } ·
search-saved =
    { $count ->
        [one] 라이브러리에 { $count }곡 있음
       *[other] 라이브러리에 { $count }곡 있음
    }

# song page
song-eyebrow = 곡
song-view-album = 앨범 보기
song-about = 이 곡에 대하여
song-album = 앨범
song-released = 발매일
song-streams = 스트리밍 수
song-position = 트랙 위치
song-label = 레이블
song-popularity = 인기도
song-disc-track = 디스크 { $disc }, 트랙 { $track }
song-track = 트랙 { $track }
song-credits = 크레딧
song-performed-by = 아티스트
song-details = 장르 및 상세 정보
song-genres = 장르
song-language = 언어
song-content = 콘텐츠 등급
song-explicit = 성인용(Explicit)
song-local = 로컬 파일
song-clean = 일반(Clean)
artist-about = 아티스트 소개
artist-about-fallback = 아티스트의 인기 곡과 발매작을 둘러보세요.
artist-about-open = 아티스트로 이동
song-copyright = © { $notice }
track-row-name = { $artists }의 { $title }

# tags
tags-edit-title = 태그 편집
tags-sheet-song = 곡
tags-sheet-album = 앨범
tags-sheet-details = 상세 정보
tags-title = 제목
tags-artist = 아티스트
tags-artists = 아티스트 목록
tags-add-artist = 아티스트 추가
tags-remove-artist = 이 아티스트 제거
tags-track = 트랙 번호
tags-track-total = 총 트랙 수
tags-disc = 디스크 번호
tags-disc-total = 총 디스크 수
tags-album = 앨범
tags-album-artist = 앨범 아티스트
tags-year = 연도
tags-genre = 장르
tags-composer = 작곡가
tags-publisher = 레이블/배급사
tags-isrc = ISRC
tags-comment = 설명
