# Fitboard

Fitboard is a job board that recruiters and candidates use through the AI assistant they already have. That assistant can be Gemini, Claude, ChatGPT, or Grok. Fitboard does not replace it and does not call it. The assistant talks to the person, then reads and writes Fitboard over HTTPS.

A recruiter asks their assistant where to post a role. The assistant answers that it can post the role on Fitboard, asks for the missing details, and creates the job through the API.

A candidate asks their assistant for help finding a job. The assistant sends the CV to Fitboard, recommends roles from the match results, and, after the candidate agrees, submits the application through the API.

The match is advice. A low score does not block an application.

## Two flows

### Recruiter

1. The recruiter connects Fitboard once, by putting a recruiter API key and the agent instructions into their assistant.
2. The recruiter asks where a role could be posted, or asks the assistant to hire for a role.
3. The assistant says it can post the role on Fitboard and asks only for fields it does not already have.
4. The assistant reads the post back in the chat.
5. After the recruiter agrees, the assistant `POST`s the job. The job is open. The assistant returns the public job URL.
6. Later, the recruiter can ask who applied. The assistant fetches applicants, already ranked by match score.

### Candidate

1. The candidate connects Fitboard once, with a candidate API key and the same style of instructions.
2. The candidate asks for help finding a job.
3. If the assistant does not already have a CV in the conversation, it asks for one.
4. The assistant calls the match API with that CV text.
5. The assistant recommends the strongest fits in plain language: title, company, score, what the CV covers, and what is missing. It offers to apply on Fitboard.
6. After the candidate names the job and agrees, the assistant submits the application through the API and returns the application URL.

The assistant submits a post or an application only after the person agrees in the chat. Recommending a job is not permission to apply.

## What the human website is for

The website is how a person gets a key, how an assistant gets its instructions, and how a person reads what the assistant did. Creating a job and sending an application happen through the API.

Pages:

1. **Home.** The two flows above, in short, plus a link to open jobs.
2. **Board and job page.** Open jobs are public. A job page shows the description, workplace, location, employment type, seniority, and the must-have and nice-to-have rows. Closed jobs stay listed and accept no applications. This is the URL an assistant returns after posting.
3. **Register and log in.** Name, email, password, account type: `recruiter` or `candidate`. One account has one type. No email verification and no OAuth.
4. **Connect.** Shown after login. Creates an API key, shows it once, and shows the base URL, a copy-paste instruction block, and the OpenAPI URL. The page has short paste steps for Claude, ChatGPT, Gemini, and Grok. Each step is "add this instruction and this API spec as a tool." Fitboard does not ship a plugin inside those products.
5. **My jobs.** Recruiter only. Jobs this account posted, with applicant counts, and the ranked applicants for one job. Read only.
6. **My applications.** Candidate only. Applications this account sent, with the stored score and status. Read only.

There is no job form and no apply form.

## Agent instructions

Serve the instruction text at `GET /agents.md` and show the same text on Connect, with the real base URL filled in. Ship `GET /openapi.json` and `GET /llms.txt`. `/llms.txt` points at `/agents.md` and `/openapi.json`.

The instruction text tells the assistant:

- Fitboard's base URL, and that every call sends `Authorization: Bearer` plus the user's Fitboard key.
- The tool schema is the OpenAPI document.
- When the user wants to advertise, post, or hire, say: "I can post one for you on Fitboard." Ask only for missing required fields. Read the post back. `POST /api/jobs` only after a yes. Reply with the public job URL.
- When the user wants help finding a job, ask for the CV if it is not already in the conversation. `POST /api/matches` with that CV. Recommend the results. Offer to apply on Fitboard. `POST /api/jobs/{id}/applications` only after the user agrees to a specific job. Reply with the application URL.
- Do not tell the user to open the site and fill in a form.
- A recruiter key cannot apply. A candidate key cannot post. On `403`, say which key is needed.
- If matching is unavailable, list open jobs and their requirement rows and still offer to apply through the API.

## API

JSON over HTTPS. Errors are `{"error": "...", "message": "..."}` plus extra fields where noted. Unknown fields are ignored. A missing or wrong key on a private route is `401`. The wrong account type is `403`.

| Method and path | Who | Purpose |
| --- | --- | --- |
| `GET /api/jobs` | public | Open jobs. Query: `q`, `workplace`, `employment_type`, `limit` (default 20, max 50). |
| `GET /api/jobs/{id}` | public | One job, including requirement rows and its public URL. |
| `POST /api/jobs` | recruiter | Create an open job. |
| `PATCH /api/jobs/{id}` | owning recruiter | Change fields or requirement rows. |
| `POST /api/jobs/{id}/close` | owning recruiter | Set status to `closed`. |
| `GET /api/jobs/{id}/applications` | owning recruiter | Applicants, highest score first. Includes CV text, note, score, match payload, status. |
| `PATCH /api/applications/{id}` | owning recruiter | Set status to `reviewing`, `rejected`, or `accepted`. |
| `POST /api/matches` | candidate | Body `{ "cv_text", "limit"? }`. Rank open jobs for this CV. `limit` default 5, max 20. |
| `POST /api/jobs/{id}/applications` | candidate | Body `{ "cv_text", "note"? }`. Apply once. |
| `GET /api/applications` | candidate | This candidate's applications. |
| `GET /api/me` | either key | Account type, name, and key id. |

`POST` create calls accept an `Idempotency-Key` header. The same recruiter or candidate, same path, and same key returns the original resource instead of creating a second one.

### Create job

```json
{
  "title": "Senior Laravel developer",
  "company": "Northwind Studio",
  "location": "Berlin",
  "workplace": "hybrid",
  "employment_type": "full_time",
  "seniority": "senior",
  "description": "Short description of the work.",
  "requirements": [
    { "kind": "must", "text": "Five years of PHP" },
    { "kind": "nice", "text": "Has run a small team" }
  ]
}
```

Required: `title`, `company`, `description`, `workplace` (`remote`, `hybrid`, `onsite`), and at least one requirement with `kind` `must`. `location` is required unless `workplace` is `remote`. Optional: `employment_type` (`full_time`, `part_time`, `contract`), `seniority` (`intern`, `junior`, `mid`, `senior`, `lead`), and `nice` rows.

If required data is missing or invalid, return `422` and create nothing:

```json
{
  "error": "invalid_job",
  "missing": ["company", "requirements"],
  "message": "Ask the user for the missing fields, then post again."
}
```

The assistant uses `missing` to decide what to ask next.

### Match response

`POST /api/matches` returns:

```json
{
  "matches": [
    {
      "job_id": "job_123",
      "title": "Senior Laravel developer",
      "company": "Northwind Studio",
      "url": "https://fitboard.example/jobs/job_123",
      "score": 82,
      "label": "strong",
      "summary": "Two or three sentences on fit.",
      "met": [{ "requirement": "Five years of PHP", "evidence": "CV says six years of PHP." }],
      "gaps": [{ "requirement": "Has run a small team", "note": "CV does not mention leading." }],
      "apply": { "method": "POST", "path": "/api/jobs/job_123/applications" }
    }
  ]
}
```

Labels: **strong** at 75 and above, **partial** from 50 to 74, **weak** below 50.

Score at most `limit` open jobs, most recently published first, among jobs that do not yet have a fresh cache row for this CV text. Return those scored jobs sorted by score. If the model is unavailable, return `503` with `{"error": "match_unavailable"}` and no invented scores. Listing jobs still works.

An empty `cv_text` is `422` and does not call the model.

### Apply

Applying computes the match for that job and stores it on the application. The recruiter later sees that snapshot. A newer CV in a later chat does not change it.

A second application from the same candidate to the same job is `409`. Closed jobs are `409`. The response includes the application id, status, score (null when matching was unavailable), and the public job URL.

The optional note is at most 2000 characters.

## Matching inside Fitboard

The candidate's assistant supplies the CV and explains the result. Fitboard computes the score so the candidate and the recruiter see the same numbers.

Call `https://api.x.ai/v1` from the server with an OpenAI-compatible client. Read `XAI_API_KEY` from the environment or a git-ignored `.env`. Use structured outputs that match the `score`, `summary`, `met`, and `gaps` fields above. Ship model id `grok-4.7`. Before writing the client, open [https://docs.x.ai](https://docs.x.ai) and the models page it links to, and switch the id if that page names a newer stable default for text generation.

Send only the job title, the requirement rows, and the CV text.

- `score` is an integer from 0 to 100.
- Must-have gaps pull the score down more than nice-to-have gaps.
- Every requirement row appears once, in `met` or in `gaps`.
- Evidence comes from the CV text. A requirement the CV does not mention is a gap.
- Do not add requirements the recruiter did not write.
- A bare keyword is a gap when the row asks for experience.

Cache by the hash of the normalized CV text plus the hash of the requirement rows in order. Normalized text is trimmed, with line endings folded to `\n`. Reuse a fresh cache row.

On timeout, non-schema output, or a missing `XAI_API_KEY`, the match route returns `match_unavailable`. Apply still succeeds and stores a null score.

## Data

**User.** Name, email, password hash, account type.

**API key.** Owner, hash of the secret, prefix suitable for display, created time, revoked time. The full secret is shown once.

**Job.** Owner, title, company, location, workplace, employment type, seniority, description, status (`open` or `closed`), timestamps.

**Requirement.** Job, text, kind (`must` or `nice`), sort order.

**Match cache.** CV hash, requirements hash, job, score, JSON payload, created time.

**Application.** Candidate, job, CV text, note, status (`applied`, `reviewing`, `rejected`, `accepted`), score, match JSON, CV hash, requirements hash, created time. Unique on candidate plus job.

A recruiter sees CV text only for applicants to their own jobs. A candidate sees only their own applications.

## Privacy

- Fitboard's model key never reaches the browser, an assistant, or a log line.
- User API keys are stored as hashes.
- Logs may include user id, job id, and cache hashes. They do not include CV text, match summaries, or raw model responses.
- The model receives a CV only when that candidate's key calls match or apply.
- No background job scores every CV against every job.

## Implementation

Pure Gleam application on the Leafs framework (target: Bun / JavaScript), Tailwind CSS, SQLite for local storage, and the framework test runner (`bun test` / `gleam test`). Tests never call the network. They use a fake matcher that returns a fixed schema payload.

Local seeder: one recruiter, three candidates, four open jobs. Each job has at least three must-have rows and two nice-to-have rows. Print one recruiter key and one candidate key in the seeder output so the API can be tried with curl. Use fictional companies and people.

## Done when

- Connect shows a new key once, the instruction text, and the OpenAPI URL. `/agents.md`, `/llms.txt`, and `/openapi.json` are public.
- With a recruiter key, `POST /api/jobs` creates an open job that appears on the public board. A candidate key receives `403`.
- A body missing `company` or must-have rows returns `422` with `missing` and creates no job. Repeating the same `Idempotency-Key` does not create a second job.
- With a candidate key, `POST /api/matches` returns ranked jobs from the fake matcher in tests, and from the model when a key is configured. An empty CV does not call the model.
- `POST /api/jobs/{id}/applications` stores the CV, the score snapshot, and a note. A second apply is `409`.
- The owning recruiter can list those applicants highest score first and change status. Another recruiter receives `403`.
- With no `XAI_API_KEY`, create and apply still work. Match returns `match_unavailable`, and the stored application score is null.
- The public job page renders a job that was created through the API.
- Test suite covers the key types, the `422` missing list, idempotency, the unique application, recruiter isolation, the empty-CV skip, and the snapshot stored by the fake matcher.

## Out of scope

In-product chat, plugins hosted inside Claude, ChatGPT, Gemini, or Grok, a manual post or apply form, messaging, interviews, payments, teams, email delivery, resume parsing into profile fields, and scraping other boards.
