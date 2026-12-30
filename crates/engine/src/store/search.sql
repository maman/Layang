-- SPDX-FileCopyrightText: 2026 Achmad Mahardi
--
-- SPDX-License-Identifier: GPL-2.0-only OR GPL-3.0-only

-- Migration from the contentless subject/people/body index. The external content
-- view reads the existing compressed body, never a second plaintext copy.
ALTER TABLE message ADD COLUMN bcc TEXT NOT NULL DEFAULT '';
ALTER TABLE message ADD COLUMN list_id TEXT NOT NULL DEFAULT '';
ALTER TABLE message ADD COLUMN delivered_to TEXT NOT NULL DEFAULT '';
ALTER TABLE message ADD COLUMN rfc822_id TEXT NOT NULL DEFAULT '';
ALTER TABLE message ADD COLUMN size_estimate INTEGER;
ALTER TABLE message ADD COLUMN filenames TEXT NOT NULL DEFAULT '';
ALTER TABLE message ADD COLUMN has_attachment INT NOT NULL DEFAULT 0;
ALTER TABLE message ADD COLUMN has_drive INT NOT NULL DEFAULT 0;
ALTER TABLE message ADD COLUMN unread INT AS (instr(' '||labels_visible||' ',' UNREAD ')>0);
ALTER TABLE message ADD COLUMN starred INT AS (instr(' '||labels_visible||' ',' STARRED ')>0);
ALTER TABLE message ADD COLUMN important INT AS (instr(' '||labels_visible||' ',' IMPORTANT ')>0);
ALTER TABLE message ADD COLUMN has_userlabels INT AS (instr(' '||labels_visible,' Label_')>0);
UPDATE message SET has_attachment=1,
    filenames=coalesce((SELECT group_concat(name,' ') FROM attachment a WHERE a.msg_key=message.msg_key),'')
    WHERE msg_key IN (SELECT msg_key FROM attachment);
UPDATE message SET has_drive=1 WHERE msg_key IN (
    SELECT msg_key FROM body WHERE instr(mail_text(text),'drive.google.com/') OR instr(mail_text(text),'docs.google.com/'));
CREATE INDEX msg_date ON message(account_key,internal_ts DESC,thread_key DESC);
CREATE INDEX msg_size ON message(account_key,size_estimate,internal_ts DESC,thread_key DESC);
CREATE INDEX msg_unread ON message(account_key,internal_ts DESC,thread_key DESC) WHERE unread=1;
CREATE INDEX msg_starred ON message(account_key,internal_ts DESC,thread_key DESC) WHERE starred=1;
CREATE INDEX msg_important ON message(account_key,internal_ts DESC,thread_key DESC) WHERE important=1;
CREATE INDEX msg_has_attachment ON message(account_key,internal_ts DESC,thread_key DESC) WHERE has_attachment=1;
CREATE INDEX msg_has_drive ON message(account_key,internal_ts DESC,thread_key DESC) WHERE has_drive=1;
CREATE INDEX msg_has_userlabels ON message(account_key,internal_ts DESC,thread_key DESC) WHERE has_userlabels=1;

CREATE TABLE search_hit(account_key INT,query_norm TEXT,thread_key INT,fetched_at INT,sort_ts INT,
    PRIMARY KEY(account_key,query_norm,thread_key)) WITHOUT ROWID;
CREATE INDEX hit_thread ON search_hit(thread_key);
CREATE INDEX hit_expiry ON search_hit(fetched_at);
CREATE TABLE contact(account_key INT, address TEXT COLLATE NOCASE, name TEXT COLLATE NOCASE,
    PRIMARY KEY(account_key,address)) WITHOUT ROWID;
CREATE INDEX contact_name ON contact(account_key,name);

DROP TABLE IF EXISTS fts;
CREATE VIEW search_content AS
    SELECT m.msg_key,subject,from_name AS sender,recipients,cc,bcc,snippet,
           mail_text(b.text) AS body,filenames,list_id,delivered_to,rfc822_id
    FROM message m LEFT JOIN body b ON b.msg_key=m.msg_key;
CREATE VIRTUAL TABLE fts USING fts5(subject,sender,recipients,cc,bcc,snippet,body,filenames,list_id,delivered_to,rfc822_id,
    content='search_content',content_rowid='msg_key',tokenize='unicode61 remove_diacritics 2',prefix='2 3');
CREATE TRIGGER index_message AFTER INSERT ON message BEGIN
    INSERT INTO fts(rowid,subject,sender,recipients,cc,bcc,snippet,body,filenames,list_id,delivered_to,rfc822_id)
    SELECT * FROM search_content WHERE msg_key=new.msg_key;
END;
CREATE TRIGGER unindex_message BEFORE DELETE ON message BEGIN
    INSERT INTO fts(fts,rowid,subject,sender,recipients,cc,bcc,snippet,body,filenames,list_id,delivered_to,rfc822_id)
    SELECT 'delete',* FROM search_content WHERE msg_key=old.msg_key;
END;
CREATE TRIGGER reindex_headers BEFORE UPDATE OF recipients,cc,bcc,list_id,delivered_to,rfc822_id,filenames ON message BEGIN
    INSERT INTO fts(fts,rowid,subject,sender,recipients,cc,bcc,snippet,body,filenames,list_id,delivered_to,rfc822_id)
    SELECT 'delete',* FROM search_content WHERE msg_key=old.msg_key;
END;
CREATE TRIGGER indexed_headers AFTER UPDATE OF recipients,cc,bcc,list_id,delivered_to,rfc822_id,filenames ON message BEGIN
    INSERT INTO fts(rowid,subject,sender,recipients,cc,bcc,snippet,body,filenames,list_id,delivered_to,rfc822_id)
    SELECT * FROM search_content WHERE msg_key=new.msg_key;
END;
CREATE TRIGGER replace_body BEFORE INSERT ON body BEGIN
    INSERT INTO fts(fts,rowid,subject,sender,recipients,cc,bcc,snippet,body,filenames,list_id,delivered_to,rfc822_id)
    SELECT 'delete',* FROM search_content WHERE msg_key=new.msg_key;
END;
CREATE TRIGGER indexed_body AFTER INSERT ON body BEGIN
    INSERT INTO fts(rowid,subject,sender,recipients,cc,bcc,snippet,body,filenames,list_id,delivered_to,rfc822_id)
    SELECT * FROM search_content WHERE msg_key=new.msg_key;
END;
CREATE TRIGGER delete_message AFTER DELETE ON message BEGIN
    DELETE FROM body WHERE msg_key=old.msg_key;
    DELETE FROM attachment WHERE msg_key=old.msg_key;
END;
PRAGMA user_version=2;
