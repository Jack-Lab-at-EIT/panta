#!/usr/bin/env bash
# main push 仅复用本仓库已成功完成、比较基线和检出树均一致的 PR CI。
set -euo pipefail

before=$(jq -er '.before | select(test("^[0-9a-f]{40}$") and . != ("0" * 40))' "$GITHUB_EVENT_PATH")
jq -e '.forced == false' "$GITHUB_EVENT_PATH" >/dev/null
git merge-base --is-ancestor "$before" HEAD
tree=$(git rev-parse 'HEAD^{tree}')

prs=$(gh api "repos/$GITHUB_REPOSITORY/commits/$GITHUB_SHA/pulls")
head=$(jq -er --arg merge "$GITHUB_SHA" --arg repo "$GITHUB_REPOSITORY" '
  [.[] | select(.merged_at != null and .merge_commit_sha == $merge and
                .base.ref == "main" and .head.repo.full_name == $repo)]
  | select(length == 1) | .[0].head.sha | select(test("^[0-9a-f]{40}$"))
' <<< "$prs")

# GitHub 的 status=success 与 head_sha 组合可能漏掉已完成的运行（任务 144）。
runs=$(gh api --method GET "repos/$GITHUB_REPOSITORY/actions/workflows/ci.yml/runs" \
  -f event=pull_request -f head_sha="$head" -F per_page=10)
candidates=$(jq -r --arg repo "$GITHUB_REPOSITORY" --arg head "$head" '
  .workflow_runs[] | select(.head_sha == $head and .head_repository.full_name == $repo and
    .event == "pull_request" and .status == "completed" and .conclusion == "success")
  | [.id, .run_attempt] | @tsv
' <<< "$runs")
marker="CI inputs $before $tree"
while IFS=$'\t' read -r id attempt; do
  [[ -n "$id" ]] || continue
  jobs=$(gh api "repos/$GITHUB_REPOSITORY/actions/runs/$id/attempts/$attempt/jobs")
  if jq -e --arg marker "$marker" '
    any(.jobs[]; .name == "detect changed paths (ubuntu)" and .conclusion == "success"
      and any(.steps[]; .name == $marker and .conclusion == "success"))
  ' <<< "$jobs" >/dev/null; then
    echo "reused=true" >> "$GITHUB_OUTPUT"
    echo "Reused successful PR CI run $id, attempt $attempt, for tree $tree and base $before."
    exit 0
  fi
done <<< "$candidates"
exit 1
