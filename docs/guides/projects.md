# When does a memory apply?

Suppose you ask for comparison tables in Orion (星河) and for short conclusions in Dawn (晨光). Both instructions can stay in one personal library. When you ask for a comparison while working in Dawn, Clumsies looks for Dawn's instructions. If you explicitly ask about Orion, the lookup follows Orion.

## Check the source and the target

Open the memory and review its project, conditions and source messages. The examples below are all statements made while working in Orion.

| What you say | What Clumsies records | When comparing options in Dawn |
| --- | --- | --- |
| “I like seeing the table first.” | A preference expressed in Orion with no project explicitly specified | Does not carry over automatically |
| “In Dawn, use prose for comparisons.” | An instruction for Dawn, observed in Orion | Follows the Dawn instruction |
| “Start comparisons with a table across all projects.” | An explicit default for all projects | A more specific conflicting instruction for Dawn takes priority |

When you ask in Dawn to “compare two database options using Orion as an example,” Clumsies can supply facts about Orion’s database. Dawn’s instructions still govern the comparison.

To correct an instruction, choose **更正** and select a known project under **适用项目**, enter a project name or explicitly select **所有项目**. If “this project” could not be resolved, check the original message before assigning it. Upgrading an old library leaves missing project information unspecified.

The Codex and Claude Code integrations use the host's explicit project information when available. When given a working directory, the local integration looks for a Git checkout. Common HTTPS and SSH URLs for the same origin can identify the same project, including linked worktrees. When no origin is recognized, the directory matters. Distinct repositories with the same name require their respective identifiers.

The integration derives a display name and an opaque identifier locally. Project fields omit full paths, remote URLs and credentials. Paths typed in a message remain part of the original. Imported files supply metadata only. Clumsies does not visit directories named by the import.

## Follow a relationship

While in Dawn, you state that Wang Wei develops Orion and that Orion uses HawDB as its database. If you later ask which database the project developed by Wang Wei uses, Clumsies can follow the developer relationship to Orion and then look up the database. This path does not activate Orion's writing preferences in Dawn.

Open linked memories to see other statements about a shared participant. Follow the related experiences to check the evidence. Correcting the database changes the current relationship and leaves the earlier statement in version history. Removing its only source affects dependent relationships. See [Correct and forget](./memory) for the difference between releasing an original and deleting an experience.

## Which relationships still apply?

“Orion uses HawDB” and “Orion uses Tauri” can both hold. If you later say “Orion no longer uses HawDB,” only the first relationship ends. Open **版本记录** (version history) to check when a change took effect and what you originally said.

When records disagree, check which object and time each one refers to. Two repositories can have the same project name. Once you identify an error, [correct or revoke the memory](./memory).
