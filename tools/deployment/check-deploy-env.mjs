// Local administrator preflight. Only read environment policy and secret names.
import { execFileSync } from 'node:child_process';

const secrets = ['CLOUDFLARE_ACCOUNT_ID', 'CLOUDFLARE_API_TOKEN'];

export function configurationCommands(target) {
  if (!['production', 'preview'].includes(target)) throw Error('Use production or preview');
  const name = 'cloudflare-' + target;
  const path = 'repos/{owner}/{repo}/environments/' + name;
  return [
    'gh api --method PUT "' + path + '" --input .github/cloudflare-environment.json',
    'gh api --method POST "' + path + '/deployment-branch-policies" -f name=main -f type=branch',
    ...secrets.map(key => 'gh secret set ' + key + ' --env ' + name),
  ];
}

export function environmentIssues(environment, branches, names) {
  const issues = [];
  if (!environment?.deployment_branch_policy?.custom_branch_policies
      || branches.length !== 1 || branches[0].name !== 'main' || branches[0].type !== 'branch') {
    issues.push('Allow only the main branch using Selected branches and tags.');
  }
  for (const name of secrets) {
    if (!names.includes(name)) issues.push('Missing environment secret ' + name);
  }
  return issues;
}

if (import.meta.main) {
  const target = process.argv[2] ?? 'production';
  const commands = configurationCommands(target);
  const name = 'cloudflare-' + target;
  const root = 'repos/{owner}/{repo}/environments';
  const gh = path => JSON.parse(execFileSync('gh', ['api', '--method', 'GET', path], { encoding: 'utf8' }));
  const environment = gh(root + '?per_page=100').environments.find(item => item.name === name);
  if (!environment) {
    console.error('Missing GitHub environment ' + name + '. Follow docs/development/maintenance.md.');
    console.error('Suggested commands for a NEW environment only. Nothing has been changed.');
    console.error(commands.join('\n'));
    process.exitCode = 1;
  } else {
    const path = root + '/' + name;
    const policies = environment.deployment_branch_policy?.custom_branch_policies
      ? gh(path + '/deployment-branch-policies?per_page=100').branch_policies : [];
    const names = gh(path + '/secrets?per_page=100').secrets.map(s => s.name);
    const issues = environmentIssues(environment, policies, names);
    for (const issue of issues) console.error(name, issue);
    if (issues.length) process.exitCode = 1;
    else console.log(name, 'main-only policy and secret names verified. Token permissions and R2 access were not tested.');
  }
}
