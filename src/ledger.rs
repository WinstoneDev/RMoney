//! Écritures et liens entre écritures.
use crate::date::Date;
use crate::money::Currency;
use std::fmt;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Transaction {
    pub id: i64,
    pub account_id: i64,
    pub booked_on: Date,
    pub value_on: Option<Date>,
    pub amount_minor: i64,
    pub currency: Currency,
    pub label: String,
    pub external_id: Option<String>,
    pub transfer_id: Option<i64>,
    pub refund_of: Option<i64>,
    pub category_id: Option<i64>,
}

/// Nature budgétaire d'une catégorie ou d'une écriture.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Income,
    Expense,
    /// Mouvement entre ses propres comptes : ni entrée, ni dépense.
    Transfer,
}

impl Transaction {
    /// `None` pour un virement interne, hors budget. Sinon la catégorie
    /// décide, puis le lien de remboursement, puis le signe.
    pub fn kind(&self, category: Option<Kind>) -> Option<Kind> {
        if self.transfer_id.is_some() || category == Some(Kind::Transfer) {
            return None;
        }
        Some(match category {
            Some(kind) => kind,
            None if self.refund_of.is_some() || self.amount_minor < 0 => Kind::Expense,
            None => Kind::Income,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LinkError {
    SameAccount,
    SameSign,
    Unbalanced,
    AlreadyLinked,
    Currency,
    NotARefund,
    RefundTooLarge,
}

impl fmt::Display for LinkError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::SameAccount => "Un virement interne relie deux comptes différents.",
            Self::SameSign => "Un virement interne relie une sortie et une entrée.",
            Self::Unbalanced => "Les deux montants diffèrent. Saisir les frais à part.",
            Self::AlreadyLinked => "Une des opérations est déjà liée.",
            Self::Currency => "Un remboursement doit être dans la devise de l’achat.",
            Self::NotARefund => "Un remboursement relie une entrée à une dépense antérieure.",
            Self::RefundTooLarge => "Les remboursements dépassent le montant de l’achat.",
        })
    }
}
impl std::error::Error for LinkError {}

pub fn check_transfer(a: &Transaction, b: &Transaction) -> Result<(), LinkError> {
    let linked = |t: &Transaction| t.transfer_id.is_some() || t.refund_of.is_some();
    if linked(a) || linked(b) {
        Err(LinkError::AlreadyLinked)
    } else if a.account_id == b.account_id {
        Err(LinkError::SameAccount)
    } else if a.amount_minor.signum() * b.amount_minor.signum() != -1 {
        Err(LinkError::SameSign)
    } else if a.currency == b.currency && a.amount_minor != -b.amount_minor {
        Err(LinkError::Unbalanced)
    } else {
        Ok(())
    }
}

/// `already` : somme des autres remboursements liés au même achat.
pub fn check_refund(
    refund: &Transaction,
    purchase: &Transaction,
    already: i64,
) -> Result<(), LinkError> {
    if refund.transfer_id.is_some() || purchase.transfer_id.is_some() {
        Err(LinkError::AlreadyLinked)
    } else if refund.currency != purchase.currency {
        Err(LinkError::Currency)
    } else if refund.amount_minor <= 0
        || purchase.amount_minor >= 0
        || refund.booked_on < purchase.booked_on
    {
        Err(LinkError::NotARefund)
    } else if already.saturating_add(refund.amount_minor) > -purchase.amount_minor {
        Err(LinkError::RefundTooLarge)
    } else {
        Ok(())
    }
}
