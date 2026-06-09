DEFINE TABLE IF NOT EXISTS developer SCHEMAFULL;
DEFINE FIELD IF NOT EXISTS github_id ON developer TYPE string;
DEFINE FIELD IF NOT EXISTS login ON developer TYPE string;
DEFINE FIELD IF NOT EXISTS name ON developer TYPE option<string>;
DEFINE FIELD IF NOT EXISTS company ON developer TYPE option<string>;
DEFINE FIELD IF NOT EXISTS bio ON developer TYPE option<string>;
DEFINE FIELD IF NOT EXISTS email ON developer TYPE option<string>;
DEFINE FIELD IF NOT EXISTS hireable ON developer TYPE option<bool>;
DEFINE FIELD IF NOT EXISTS blog ON developer TYPE option<string>;
DEFINE FIELD IF NOT EXISTS location ON developer TYPE option<string>;
DEFINE FIELD IF NOT EXISTS followers ON developer TYPE number;
DEFINE FIELD IF NOT EXISTS following ON developer TYPE number;
DEFINE FIELD IF NOT EXISTS public_repos ON developer TYPE number;
DEFINE FIELD IF NOT EXISTS created_at ON developer TYPE datetime;
DEFINE FIELD IF NOT EXISTS updated_at ON developer TYPE datetime;
DEFINE FIELD IF NOT EXISTS crawled_at ON developer TYPE datetime;
DEFINE INDEX IF NOT EXISTS idx_developer_github_id ON developer COLUMNS github_id UNIQUE;

DEFINE TABLE IF NOT EXISTS repository SCHEMAFULL;
DEFINE FIELD IF NOT EXISTS github_id ON repository TYPE string;
DEFINE FIELD IF NOT EXISTS name ON repository TYPE string;
DEFINE FIELD IF NOT EXISTS full_name ON repository TYPE string;
DEFINE FIELD IF NOT EXISTS owner_login ON repository TYPE string;
DEFINE FIELD IF NOT EXISTS owner_type ON repository TYPE string;
DEFINE FIELD IF NOT EXISTS homepage ON repository TYPE option<string>;
DEFINE FIELD IF NOT EXISTS license_spdx_id ON repository TYPE option<string>;
DEFINE FIELD IF NOT EXISTS language ON repository TYPE option<string>;
DEFINE FIELD IF NOT EXISTS topics ON repository TYPE array<string>;
DEFINE FIELD IF NOT EXISTS description ON repository TYPE option<string>;
DEFINE FIELD IF NOT EXISTS archived ON repository TYPE bool;
DEFINE FIELD IF NOT EXISTS fork ON repository TYPE bool;
DEFINE FIELD IF NOT EXISTS size ON repository TYPE number;
DEFINE FIELD IF NOT EXISTS stargazers_count ON repository TYPE number;
DEFINE FIELD IF NOT EXISTS forks_count ON repository TYPE number;
DEFINE FIELD IF NOT EXISTS open_issues ON repository TYPE number;
DEFINE FIELD IF NOT EXISTS watchers ON repository TYPE number;
DEFINE FIELD IF NOT EXISTS network_count ON repository TYPE number;
DEFINE FIELD IF NOT EXISTS created_at ON repository TYPE datetime;
DEFINE FIELD IF NOT EXISTS updated_at ON repository TYPE datetime;
DEFINE FIELD IF NOT EXISTS pushed_at ON repository TYPE datetime;
DEFINE FIELD IF NOT EXISTS crawled_at ON repository TYPE datetime;
DEFINE FIELD IF NOT EXISTS raw ON repository TYPE string;
DEFINE INDEX IF NOT EXISTS idx_repo_github_id ON repository COLUMNS github_id UNIQUE;

DEFINE TABLE IF NOT EXISTS contribution SCHEMAFULL;
DEFINE FIELD IF NOT EXISTS developer ON contribution TYPE record<developer>;
DEFINE FIELD IF NOT EXISTS repository ON contribution TYPE record<repository>;
DEFINE FIELD IF NOT EXISTS role ON contribution TYPE string
    ASSERT $value IN ["owner", "contributor"];
DEFINE FIELD IF NOT EXISTS contributions ON contribution TYPE number;
DEFINE FIELD IF NOT EXISTS crawled_at ON contribution TYPE datetime;
DEFINE INDEX IF NOT EXISTS idx_contribution_pair ON contribution COLUMNS developer, repository UNIQUE;

DEFINE TABLE IF NOT EXISTS crawl_task SCHEMAFULL;
DEFINE FIELD IF NOT EXISTS kind ON crawl_task TYPE string
    ASSERT $value IN ["fetch_repo", "fetch_contributors", "fetch_user", "fetch_user_repos"];
DEFINE FIELD IF NOT EXISTS dedupe_key ON crawl_task TYPE string;
DEFINE FIELD IF NOT EXISTS payload ON crawl_task TYPE string;
DEFINE FIELD IF NOT EXISTS status ON crawl_task TYPE string
    ASSERT $value IN ["pending", "in_progress", "done", "failed"];
DEFINE FIELD IF NOT EXISTS attempt ON crawl_task TYPE number DEFAULT 0;
DEFINE FIELD IF NOT EXISTS claimed_at ON crawl_task TYPE option<datetime>;
DEFINE FIELD IF NOT EXISTS last_error ON crawl_task TYPE option<string>;
DEFINE FIELD IF NOT EXISTS created_at ON crawl_task TYPE datetime;
DEFINE FIELD IF NOT EXISTS updated_at ON crawl_task TYPE datetime;
DEFINE INDEX IF NOT EXISTS idx_task_dedupe ON crawl_task COLUMNS kind, dedupe_key UNIQUE;
DEFINE INDEX IF NOT EXISTS idx_task_status ON crawl_task COLUMNS status;
