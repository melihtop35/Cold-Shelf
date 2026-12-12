import type {
  GameRichMetadata,
  GroupedGameEntry,
  PersonalGameCopy,
  UnifiedGameEntry,
} from "../types/ipc";

function metadataChanged(
  prev: GameRichMetadata | null | undefined,
  next: GameRichMetadata | null | undefined,
): boolean {
  if ((prev ?? null) === (next ?? null)) return false;
  if (!prev || !next) return true;
  return (
    prev.updatedAt !== next.updatedAt ||
    prev.coverPath !== next.coverPath ||
    prev.heroPath !== next.heroPath ||
    prev.logoPath !== next.logoPath ||
    prev.iconPath !== next.iconPath ||
    prev.source !== next.source ||
    prev.userLocked !== next.userLocked ||
    prev.title !== next.title ||
    prev.description !== next.description
  );
}

function unifiedCopyChanged(prev: UnifiedGameEntry, next: UnifiedGameEntry): boolean {
  if (
    prev.title !== next.title ||
    prev.installPath !== next.installPath ||
    prev.executableRelPath !== next.executableRelPath ||
    prev.sizeBytes !== next.sizeBytes ||
    prev.gamePassCatalog !== next.gamePassCatalog ||
    prev.archivalBlockedReason !== next.archivalBlockedReason ||
    JSON.stringify(prev.emulatorGame ?? null) !== JSON.stringify(next.emulatorGame ?? null) ||
    prev.status.installed !== next.status.installed ||
    prev.status.archivedOnShelf !== next.status.archivedOnShelf ||
    prev.status.ownedCloudOnly !== next.status.ownedCloudOnly ||
    prev.shelfArchives.length !== next.shelfArchives.length ||
    prev.shelfArchives[0]?.archiveId !== next.shelfArchives[0]?.archiveId ||
    prev.shelfArchives[0]?.archivePath !== next.shelfArchives[0]?.archivePath ||
    metadataChanged(prev.metadata, next.metadata)
  ) {
    return true;
  }
  return false;
}

function groupedEntryEqual(prev: GroupedGameEntry, next: GroupedGameEntry): boolean {
  if (prev === next) return true;
  if (
    prev.groupId !== next.groupId ||
    prev.hasInstalledCopy !== next.hasInstalledCopy ||
    prev.hasArchivedCopy !== next.hasArchivedCopy ||
    prev.copies.length !== next.copies.length ||
    prev.storeBadges.length !== next.storeBadges.length
    || JSON.stringify(prev.personal ?? []) !== JSON.stringify(next.personal ?? [])
  ) {
    return false;
  }
  if (
    prev.primary.store !== next.primary.store ||
    prev.primary.storeAppId !== next.primary.storeAppId ||
    unifiedCopyChanged(prev.primary, next.primary)
  ) {
    return false;
  }
  for (let i = 0; i < next.copies.length; i++) {
    if (
      prev.copies[i].store !== next.copies[i].store ||
      prev.copies[i].storeAppId !== next.copies[i].storeAppId ||
      unifiedCopyChanged(prev.copies[i], next.copies[i])
    ) {
      return false;
    }
  }
  for (let i = 0; i < next.storeBadges.length; i++) {
    if (
      prev.storeBadges[i].store !== next.storeBadges[i].store ||
      prev.storeBadges[i].gameKey !== next.storeBadges[i].gameKey ||
      prev.storeBadges[i].status !== next.storeBadges[i].status ||
      prev.storeBadges[i].isPrimary !== next.storeBadges[i].isPrimary
    ) {
      return false;
    }
  }
  return true;
}

export function patchGroupedPersonalData(
  groups: GroupedGameEntry[],
  copies: PersonalGameCopy[],
): GroupedGameEntry[] {
  const updated = new Map(copies.map((copy) => [copy.gameKey, copy]));
  return groups.map((group) => {
    const relevant = group.copies
      .map((copy) => updated.get(`${copy.store}:${copy.storeAppId}`))
      .filter((copy): copy is PersonalGameCopy => copy !== undefined);
    if (relevant.length === 0) return group;
    const existing = (group.personal ?? []).filter((copy) => !updated.has(copy.gameKey));
    return { ...group, personal: [...existing, ...relevant].sort((a, b) => a.gameKey.localeCompare(b.gameKey)) };
  });
}

/**
 * Diff-merges newly fetched grouped library entries against the existing React array,
 * preserving referential identity for unchanged rows to avoid full-grid re-renders.
 */
export function mergeGroupedLibraryDiff(
  prevList: GroupedGameEntry[],
  nextList: GroupedGameEntry[],
): GroupedGameEntry[] {
  if (prevList.length === 0) return nextList;
  const prevByKey = new Map<string, GroupedGameEntry>();
  for (const item of prevList) {
    prevByKey.set(item.groupId, item);
  }

  let anyChanged = prevList.length !== nextList.length;
  const merged = nextList.map((nextItem, index) => {
    const prevItem = prevByKey.get(nextItem.groupId);
    if (prevItem && groupedEntryEqual(prevItem, nextItem)) {
      if (!anyChanged && prevList[index]?.groupId !== nextItem.groupId) {
        anyChanged = true;
      }
      return prevItem;
    }
    anyChanged = true;
    return nextItem;
  });

  return anyChanged ? merged : prevList;
}

/**
 * Applies buffered metadata updates onto only matching grouped library items,
 * keeping all unrelated game objects referentially identical.
 */
export function patchGroupedMetadataDiff(
  prevList: GroupedGameEntry[],
  updates: Map<string, GameRichMetadata>,
): GroupedGameEntry[] {
  if (updates.size === 0 || prevList.length === 0) return prevList;
  let anyChanged = false;

  const nextList = prevList.map((group) => {
    const primaryKey = `${group.primary.store}:${group.primary.storeAppId}`;
    const primaryPatch = updates.get(primaryKey);
    let copiesChanged = false;
    const nextCopies = group.copies.map((copy) => {
      const copyKey = `${copy.store}:${copy.storeAppId}`;
      const patch = updates.get(copyKey);
      if (!patch || !metadataChanged(copy.metadata, patch)) {
        return copy;
      }
      copiesChanged = true;
      return { ...copy, metadata: patch };
    });

    const primaryChanged =
      Boolean(primaryPatch) && metadataChanged(group.primary.metadata, primaryPatch);

    if (!primaryChanged && !copiesChanged) {
      return group;
    }

    anyChanged = true;
    return {
      ...group,
      primary:
        primaryChanged && primaryPatch
          ? { ...group.primary, metadata: primaryPatch }
          : group.primary,
      copies: copiesChanged ? nextCopies : group.copies,
    };
  });

  return anyChanged ? nextList : prevList;
}
