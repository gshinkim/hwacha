import { useState } from "react";
import clsx from "clsx";
import type { Metadata } from "@/features/savedData";
import styles from "./ProjectItem.module.css";
import buttonStyles from "@/components/Button.module.css";

import ThreeDotsIcon from "@/assets/icons/ThreeDotsIcon.svg?react";
import TrashIcon from "@/assets/icons/TrashIcon.svg?react";

import { timestampToNumericDate } from "@/features/formatUtils";
import { getPropertyFromCssGradient } from "@/features/cssGradients";

import PulseLoader from "@/components/PulseLoader";
import {
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuRoot,
  DropdownMenuTrigger,
} from "@/components/DropdownMenu";

export interface ProjectItemProps {
  metadata: Metadata;
  isLoading: boolean;
  onSelect: () => void;
  onDelete: () => void;
}

const getIconTextFromName = (name: string) => {
  const words = name.split(" ").filter((w) => w[0]?.match(/[a-zA-Z]/g));
  if (words.length === 0) {
    return "M";
  } else if (1 <= words.length && words.length <= 3) {
    return words[0][0].toUpperCase();
  } else {
    return words[0][0].toUpperCase() + words[1][0].toUpperCase();
  }
};

const ProjectItem = ({
  metadata,
  isLoading,
  onSelect,
  onDelete,
}: ProjectItemProps) => {
  // two-step delete, same idea as Close Project and the Scripts file list: the menu only asks
  const [confirming, setConfirming] = useState(false);

  if (confirming) {
    return (
      <div
        className={clsx(styles.item, styles.confirm)}
        role="alertdialog"
        aria-label={`Delete project ${metadata.name}`}
        onKeyDown={(e) => e.key === "Escape" && setConfirming(false)}
      >
        <span className={styles.confirmText}>
          Delete “{metadata.name}”? This cannot be undone.
        </span>
        <button
          className={buttonStyles.default}
          autoFocus
          onClick={() => setConfirming(false)}
        >
          Cancel
        </button>
        <button
          className={clsx(buttonStyles.default, styles.danger)}
          onClick={() => {
            setConfirming(false);
            onDelete();
          }}
        >
          Delete
        </button>
      </div>
    );
  }

  return (
    <div className={styles.item}>
      <button className={styles.main} disabled={isLoading} onClick={onSelect}>
        <div
          className={styles.icon}
          aria-hidden
          style={{
            background: getPropertyFromCssGradient(metadata.icon.color),
          }}
        >
          <span className={styles.iconText}>
            {getIconTextFromName(metadata.name)}
          </span>
        </div>
        <div className={styles.details}>
          <h4 className={styles.name}>{metadata.name}</h4>
          <span className={styles.date}>
            Created: {timestampToNumericDate(metadata.created)}
          </span>
          <span className={styles.date}>
            Updated: {timestampToNumericDate(metadata.updated)}
          </span>
        </div>
      </button>
      <div className={styles.moreContainer}>
        {isLoading ? (
          <PulseLoader className={styles.loader} size="0.3rem" />
        ) : (
          <DropdownMenuRoot>
            <DropdownMenuTrigger>
              <button className={styles.more} aria-label="More">
                <ThreeDotsIcon className={styles.moreIcon} aria-hidden />
              </button>
            </DropdownMenuTrigger>
            <DropdownMenuContent>
              <DropdownMenuItem
                name="Delete…"
                destructive
                onSelect={() => setConfirming(true)}
                icon={<TrashIcon width="1em" height="1em" />}
              />
            </DropdownMenuContent>
          </DropdownMenuRoot>
        )}
      </div>
    </div>
  );
};

export default ProjectItem;
